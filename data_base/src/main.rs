#![allow(unused_parens)]

use std::{iter::once, net::SocketAddr, time::{Duration, Instant}};

use rand::random_range;
use vector_clock::{group::TcpGroup, replication::Replicated, state::Replicable, types::{Counter, CounterCommand}};
use clap::Parser;

fn parse_addr(s: &str) -> Result<SocketAddr, String> {
    if let Ok(port) = s.parse::<u16>() {
        Ok(SocketAddr::from(([127, 0, 0, 1], port)))
    } else {
        s.parse().map_err(|e: std::net::AddrParseError| e.to_string())
    }
}

#[derive(Parser)]
pub struct Args {
    #[arg(short, long, value_parser = parse_addr)]
    pub local: SocketAddr,
    #[arg(short, long, num_args = 1.., value_parser = parse_addr)]
    pub peers: Vec<SocketAddr>,
}

fn main() {
    let args = Args::parse();

    let group_count = args.peers.len() + 1;

    let mut group = TcpGroup::new(args.local);
    group.add_nodes(args.peers.into_iter());

    println!("Waiting for all nodes to connect...");
    loop {
        group.poll_with_timeout(Duration::from_secs(1));

        if group.ids().count() == group_count {
            println!("All {group_count} nodes are connected.");
            break
        }
    }

    let mut data = Replicated::<Counter>::new(group);

    let mut t = Instant::now();
    
    let mut remaining_commands = 0;
    let interval = 0.1..=0.5;
    let mut wait_time = random_range(interval.clone());

    loop {
        data.poll_with_timeout(Duration::from_millis(50));
        
        data.sync_one();

        if t.elapsed().as_secs_f32() < wait_time { continue }
        t = Instant::now();

        if remaining_commands == 0 {
            let mut c = Counter::default();

            let mut log1 = data.log().iter().cloned().collect::<Vec<_>>();
            let log2 = data.log().clone();

            for (entry, next_entry) in log1.iter_mut().zip(log2) {
                let concurrent = if entry.timestamp <= next_entry.timestamp { "" } else { " [concurrent]" };
                println!("{} {}, {}{}, {:?}", entry.id.sender, entry.id.number, entry.timestamp, concurrent, entry.command);
                c.apply_log(once(entry));
            }

            println!("{} total entries.", data.log().iter().count());

            println!("Result from logs: {:?}", c);

            break
        }
        
        wait_time = random_range(interval.clone());

        if remaining_commands > 0 {
            if rand::random_bool(0.5) {
                data.apply(CounterCommand::Increment(1));
            }
            else {
                data.apply(CounterCommand::Decrement(1));
            }
            remaining_commands -= 1;
            if remaining_commands == 0 {
                wait_time = 3.0;
            }
        }
    }
}
