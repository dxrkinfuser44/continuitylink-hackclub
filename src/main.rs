use sha2::{Digest, Sha256};
use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write, stdin};
use std::net::{TcpListener, TcpStream};
use std::path::Path;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() == 1 {
        receiver();
    } else {
        sender(&args[1]);
    }
}

// fn receiver() {
//     let listening = TcpListener::bind("0.0.0.0:3000").unwrap();
//     println!("Waiting for connection.");
//     let (comms, _) = listening.accept().unwrap();
//     let mut reader = BufReader::new(comms);

//     loop {
//         let mut header = String::new();
//         if reader.read_line(&mut header).unwrap() == 0 {
//             break;
//         }
//         let header = header.trim_end_matches('\n');
//         if let Some(text) = header.strip_prefix("MSG ") {
//             println!("Got message: {text}")
//         } else if let Some(info) = header.strip_prefix("FILE ") {
//             receive_file(&mut reader, info).unwrap();
//             println!("Got file: {info}")
//         }
//     }

//     // for line in BufReader::new(comms).lines() {
//     //     println!("Got message: {}", line.unwrap());
//     // }
// }

fn receiver() {
    let listening = TcpListener::bind("0.0.0.0:3000").unwrap();
    println!("Waiting for connections.");

    for comms in listening.incoming() {
        if let Err(e) = comms.and_then(handle) {
            println!("Connection error: {e}");
        }
        println!("Disconnected. Waiting again.");
    }
}

fn handle(comms: TcpStream) -> io::Result<()> {
    let mut reader = BufReader::new(comms);
    let mut header = String::new();

    while reader.read_line(&mut header)? != 0 {
        let line = header.trim_end_matches('\n');
        if let Some(text) = line.strip_prefix("MSG ") {
            println!("Got message: {text}");
        } else if let Some(info) = line.strip_prefix("FILE ") {
            let verified = receive_file(&mut reader, info)?;
            let reply = if verified { "OK" } else { "BAD" };
            writeln!(reader.get_mut(), "{reply}")?;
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
    let name = Path::new(name)
        .file_name()
        .ok_or_else(|| io::Error::other("bad file name"))?;
    let path = format!("received_{}", name.to_string_lossy());
    let mut file = File::create_new(&path)?;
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

fn hash_file(path: &str) -> io::Result<String> {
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

fn sender(address: &str) {
    let mut comms = TcpStream::connect((address, 3000)).unwrap();
    println!("Connection established. Type msg or /send <path>.");

    for line in stdin().lines() {
        // writeln!(comms, "{}", line.unwrap()).unwrap();
        let line = line.unwrap();
        if let Some(path) = line.strip_prefix("/send") {
            if let Err(e) = send_file(&mut comms, path.trim()) {
                println!("Could not send {e}")
            }
        } else {
            writeln!(comms, "MSG {line}").unwrap();
        }
    }
}

fn send_file(comms: &mut TcpStream, path: &str) -> io::Result<()> {
    let file = File::open(path)?;
    let info = file.metadata()?;
    if !info.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let size = info.len();
    let hash = hash_file(path)?;
    let name = Path::new(path).file_name().unwrap().to_string_lossy();
    writeln!(comms, "FILE {size} {hash} {name}")?;
    std::io::copy(&mut file.take(size), comms)?;
    let mut reply = String::new();
    BufReader::new(comms).read_line(&mut reply)?;
    if reply.trim_end() != "OK" {
        return Err(io::Error::other("receiver did not verify the file"));
    }
    println!("Sent and verified {name} ({size} bytes)");
    Ok(())
}
