use std::env;
use std::io::{BufRead, BufReader, Write, stdin};
use std::net::{TcpListener, TcpStream};

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() == 1 {
        receiver();
    } else {
        sender(&args[1]);
    }
}

fn receiver() {
    let listening = TcpListener::bind("0.0.0.0:3000").unwrap();
    println!("Waiting for connection.");
    let (comms, _) = listening.accept().unwrap();
    for line in BufReader::new(comms).lines() {
        println!("Got message: {}", line.unwrap());
    }
}

fn sender(address: &str) {
    let mut comms = TcpStream::connect((address, 3000)).unwrap();
    println!("Connection established. Type msg and press enter.");

    for line in stdin().lines() {
        writeln!(comms, "{}", line.unwrap()).unwrap();
    }
}
