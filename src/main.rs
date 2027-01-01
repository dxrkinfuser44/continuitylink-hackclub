use sha2::{Digest, Sha256};
use std::env;
use std::fs::File;
use std::io::stdin;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use std::time::Instant;

type Link = Arc<Mutex<Option<TcpStream>>>;

static HOST_APPROVE: AtomicBool = AtomicBool::new(false);
static GUEST_APPROVE: AtomicBool = AtomicBool::new(false);
static IS_HOST: AtomicBool = AtomicBool::new(false);

fn approved() -> bool {
    HOST_APPROVE.load(Ordering::SeqCst) && GUEST_APPROVE.load(Ordering::SeqCst)
}

fn host_approval() -> &'static AtomicBool {
    if IS_HOST.load(Ordering::SeqCst) {
        &HOST_APPROVE
    } else {
        &GUEST_APPROVE
    }
}

fn guest_approval() -> &'static AtomicBool {
    if IS_HOST.load(Ordering::SeqCst) {
        &GUEST_APPROVE
    } else {
        &HOST_APPROVE
    }
}

fn main() {
    let address = env::args().nth(1);
    IS_HOST.store(address.is_none(), Ordering::SeqCst);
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

            if !approved() {
                println!("Connection error: not approved");
                std::process::exit(0);
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn run(comms: TcpStream, link: &Link) -> io::Result<()> {
    let closer = comms.try_clone()?;
    let peer = comms.peer_addr()?.ip();
    HOST_APPROVE.store(false, Ordering::SeqCst);
    GUEST_APPROVE.store(false, Ordering::SeqCst);
    *link.lock().unwrap() = Some(comms.try_clone()?);
    println!("Connect to {peer}? (y/n)");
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
        if line == "YES" {
            guest_approval().store(true, Ordering::SeqCst);
            if approved() {
                println!("Connection approved");
            }
        } else if !approved() {
            return Err(io::Error::other("data sent before approval"));
        } else if let Some(text) = line.strip_prefix("MSG ") {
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
    let start = Instant::now();
    let copied = std::io::copy(&mut reader.take(size), &mut file)?;
    let seconds = start.elapsed().as_secs_f64();
    if copied == size && hash_file(&path)? == expected {
        let speed = human_size((size as f64 / seconds) as u64);
        println!(
            "Saved and verified {path} ({} in {seconds:.1}s, {speed}/s)",
            human_size(size)
        );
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
        if line == "/quit" {
            break;
        } else if line == "/help" {
            println!(
                "Type messages in normally to send in plaintext, or use /send <path> to send files or folders over the link. Run /quit to quit the app, and /help to bring this message up at any time."
            );
            continue;
        }
        if !host_approval().load(Ordering::SeqCst) {
            answer(&link, &line);
            continue;
        }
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

fn answer(link: &Link, line: &str) {
    let mut guard = link.lock().unwrap();
    let Some(comms) = guard.as_mut() else {
        println!("not yet connected");
        return;
    };
    match line.trim() {
        "y" => {
            host_approval().store(true, Ordering::SeqCst);
            if writeln!(comms, "YES").is_err() {
                println!("Disconnected");
            } else if approved() {
                println!("Connection approved");
            } else {
                println!("Waiting for approval");
            }
        }
        "n" => {
            println!("Declined");
            let _ = comms.shutdown(Shutdown::Both);
        }
        _ => println!("please type y or n"),
    }
}

fn send_message(link: &Link, text: &str) -> io::Result<()> {
    let mut guard = link.lock().unwrap();
    let comms = guard
        .as_mut()
        .ok_or_else(|| io::Error::other("not connected"))?;
    if !approved() {
        return Err(io::Error::other("not yet approved"));
    }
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
    if !approved() {
        return Err(io::Error::other("not yet approved"));
    }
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

fn human_size(bytes: u64) -> String {
    let units = ["B", "KiB", "MiB", "GiB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < units.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", units[unit])
    }
}

//tests written by claude sonnet
//
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes() {
        assert_eq!(human_size(500), "500 B");
        assert_eq!(human_size(1536), "1.5 KiB");
        assert_eq!(human_size(3 * 1024 * 1024), "3.0 MiB");
    }
}
