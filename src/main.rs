use sha2::{Digest, Sha256};
use std::env;
use std::fs::File;
use std::io::stdin;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Component, Path};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

type Link = Arc<Mutex<Option<TcpStream>>>;

fn main() {
    let address = env::args().nth(1);
    let link: Link = Arc::default();
    let shared = Arc::clone(&link);

    thread::spawn(move || match address {
        Some(address) => connect(&address, shared),
        None => listen(shared),
    });
    read_input(link);
}

fn listen(link: Link) {
    let listener = TcpListener::bind("0.0.0.0:3000").expect("could not listen.");
    println!("Waiting for connection.");
    for comms in listener.incoming() {
        if let Err(e) = comms.and_then(|comms| run(comms, &link)) {
            println!("Connection error: {e}")
        }
    }
}

fn connect(address: &str, link: Link) {
    loop {
        if let Ok(comms) = TcpStream::connect((address, 3000)) {
            if let Err(e) = run(comms, &link) {
                println!("Connection error. {e}");
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn run(comms: TcpStream, link: &Link) -> io::Result<()> {
    let closer = comms.try_clone()?;
    *link.lock().unwrap() = Some(comms.try_clone()?);
    println!("Connected");
    let result = handle(comms, link);
    let _ = closer.shutdown(Shutdown::Both);
    *link.lock().unwrap() = None;
    println!("Disconnected");
    result
}

fn handle(comms: TcpStream, link: &Link) -> io::Result<()> {
    let mut reader = BufReader::new(comms);
    let mut header = String::new();

    while reader.read_line(&mut header)? != 0 {
        let line = header.trim_end_matches('\n');
        if let Some(text) = line.strip_prefix("MSG ") {
            println!("Got message: {text}");
        } else if let Some(info) = line.strip_prefix("FILE ") {
            let verified = receive_file(&mut reader, info)?;
            let reply = if verified { "OK" } else { "BAD" };
            let name = info.splitn(3, ' ').nth(2).unwrap_or("file");
            if let Some(comms) = link.lock().unwrap().as_mut() {
                writeln!(comms, "{reply} {name}")?;
            }
        } else if let Some(name) = line.strip_prefix("OK ") {
            println!("{name} arrived and was verified.");
        } else if let Some(name) = line.strip_prefix("BAD ") {
            println!("The other side could not save {name}.");
        }
        header.clear();
    }
    Ok(())
}

fn receive_file(reader: &mut impl BufRead, info: &str) -> io::Result<bool> {
    let mut parts = info.splitn(3, ' ');
    let (Some(size), Some(expected), Some(name)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err(io::Error::other("bad file header"));
    };
    let size: u64 = size.parse().map_err(io::Error::other)?;
    let safe = Path::new(name)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if name.is_empty() || !safe {
        return Err(io::Error::other("bad file name"));
    }
    let path = format!("received_{name}");
    if let Some(parent) = Path::new(&path).parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = match File::create_new(&path) {
        Ok(file) => file,
        Err(e) => {
            io::copy(&mut reader.take(size), &mut io::sink())?;
            println!("Could not create {path}: {e}");
            return Ok(false);
        }
    };
    let copied = std::io::copy(&mut reader.take(size), &mut file)?;
    if copied == size && hash_file(&path)? == expected {
        println!("Saved and verified {path} ({size} bytes)");
        Ok(true)
    } else {
        std::fs::remove_file(&path)?;
        println!("Verification failed, deleted {path}");
        Ok(false)
    }
}

fn hash_file(path: impl AsRef<Path>) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

// fn sender(address: &str) {
//     let mut comms = TcpStream::connect((address, 3000)).unwrap();
//     println!("Connection established. Type msg or /send <path>.");

//     for line in stdin().lines() {
//         // writeln!(comms, "{}", line.unwrap()).unwrap();
//         let line = line.unwrap();
//         if let Some(path) = line.strip_prefix("/send") {
//             if let Err(e) = send_file(&mut comms, path.trim()) {
//                 println!("Could not send {e}")
//             }
//         } else {
//             writeln!(comms, "MSG {line}").unwrap();
//         }
//     }
// }

fn read_input(link: Link) {
    for line in stdin().lines() {
        let line = line.unwrap();
        let result = if let Some(path) = line.strip_prefix("/send ") {
            let path = path.trim();
            let path = match path.strip_prefix("~/") {
                Some(rest) => format!("{}/{rest}", env::var("HOME").unwrap_or_default()),
                None => path.to_string(),
            };
            let path = Path::new(&path);
            match path.file_name() {
                Some(name) => send_path(&link, path, &name.to_string_lossy()),
                None => Err(io::Error::other("give a file or folder name")),
            }
        } else {
            send_message(&link, &line)
        };
        if let Err(e) = result {
            println!("Could not send: {e}");
        }
    }
}

fn send_message(link: &Link, text: &str) -> io::Result<()> {
    let mut guard = link.lock().unwrap();
    let comms = guard
        .as_mut()
        .ok_or_else(|| io::Error::other("not connected"))?;
    writeln!(comms, "MSG {text}")
}

fn send_file(link: &Link, path: &Path, name: &str) -> io::Result<()> {
    let file = File::open(path)?;
    let info = file.metadata()?;
    if !info.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let size = info.len();
    let hash = hash_file(path)?;
    let mut guard = link.lock().unwrap();
    let comms = guard
        .as_mut()
        .ok_or_else(|| io::Error::other("not connected"))?;
    writeln!(comms, "FILE {size} {hash} {name}")?;
    std::io::copy(&mut file.take(size), comms)?;
    println!("Sent {name}, waiting for confirmation");
    Ok(())
}

fn send_path(link: &Link, path: &Path, name: &str) -> io::Result<()> {
    if !path.is_dir() {
        return send_file(link, path, name);
    };
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_symlink() {
            continue;
        }
        let child = format!("{name}/{}", entry.file_name().to_string_lossy());
        send_path(link, &entry.path(), &child)?;
    }
    Ok(())
}
