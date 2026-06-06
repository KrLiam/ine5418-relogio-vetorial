#![allow(unused_parens)]

use std::{net::SocketAddr, time::{Duration, Instant}};

use vector_clock::group::TcpGroup;
use clap::Parser;

#[derive(Parser)]
pub struct Args {
    #[arg(short, long)]
    pub local: SocketAddr,
    #[arg(short, long, num_args = 1..)]
    pub peers: Vec<SocketAddr>,
    #[arg(short, long, default_value_t = ("".to_owned()))]
    pub message: String,
    #[arg(short, long, default_value_t = 2)]
    pub interval: u64,
}

fn main() {
    let args = Args::parse();

    let mut group = TcpGroup::<String>::new(args.local);
    group.add_nodes(args.peers.iter().cloned());

    let mut n = 0;
    let mut t = Instant::now();
    loop {
        let timeout = (t.elapsed().as_secs_f32() - args.interval as f32).max(0.0);
        group.poll_with_timeout(Duration::from_secs_f32(timeout));

        for message in group.read() {
            println!("Received message from {}: {}", message.sender, message.value);
        }

        if args.message.len() > 0 {
            if t.elapsed().as_secs_f32() < args.interval as f32 { continue }
            t = Instant::now();

            let i = n % args.peers.len();
            n += 1;
            let Some(dest) = group.peer_id(args.peers[i]) else { continue };
            let message = format!("{} {}", args.message, n);
            group.send(dest, message);
        }
    }
}
