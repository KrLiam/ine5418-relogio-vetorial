#![allow(unused_parens)]

use std::{iter::once, net::SocketAddr, time::{Duration, Instant}};

use rand::random_range;
use vector_clock::{group::TcpGroup, replication::Replicated, state::Replicable, types::{Counter, CounterCommand, map::{Map, MapCommand}}};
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

    let mut data = Replicated::<Map<u32, Counter>>::new(group);

    let mut t = Instant::now();
    
    let mut remaining_commands = 100;
    let interval = 0.01..=0.01;
    let mut wait_time = random_range(interval.clone());

    loop {
        data.poll_with_timeout(Duration::from_millis(50));
        
        data.sync_one();

        if t.elapsed().as_secs_f32() < wait_time { continue }
        t = Instant::now();

        if remaining_commands == 0 {
            let mut c = Map::<u32, Counter>::default();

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
            let action = match random_range(0..10) {
                0..2 => "insert",
                2..8 => "modify",
                8..=9 => "remove",
                _ => "insert"
            };
            let key = random_range(0..5);

            let has_key = data.get().get(&key).is_some();
            match (action, has_key) {
                ("insert", _) | ("modify", false) => {
                    let val = random_range(0..=0);
                    data.apply(MapCommand::Insert(key, Counter::new(val)));
                }
                ("modify", true) => {
                    data.apply(MapCommand::Modify(key, CounterCommand::Increment(1)));
                }
                ("remove", _) => {
                    data.apply(MapCommand::Remove(key));
                }
                _ => {}
            }
            remaining_commands -= 1;
            if remaining_commands == 0 {
                wait_time = 3.0;
            }
        }
    }
}
