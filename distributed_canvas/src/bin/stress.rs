use std::{net::SocketAddr, time::Duration};

use rand::Rng;
use vector_clock::{
    group::TcpGroup,
    replication::Replicated,
    types::{Atom, Map, MapCommand},
};

type Canvas = Map<(usize, usize), Atom<String>>;

const ROWS: usize = 32;
const COLS: usize = 32;
const COLORS: &[&str] = &["Red", "Green", "Blue", "Yellow"];
const CHANGES_PER_TICK: usize = 8;
const TICK_MS: u64 = 50;

fn main() {
    let mut args = std::env::args().skip(1);
    let own_addr: SocketAddr = args
        .next()
        .expect("Usage: stress <own-addr> [<peer-addr>...]")
        .parse()
        .expect("Invalid own address");

    let peers: Vec<SocketAddr> = args
        .map(|a| a.parse().expect("Invalid peer address"))
        .collect();

    let mut replicated: Replicated<Canvas> = Replicated::new(TcpGroup::new(own_addr));
    for addr in &peers {
        replicated.group_mut().add_node(*addr);
    }

    println!("stress on {own_addr}, peers: {peers:?}");

    let mut rng = rand::thread_rng();
    let mut tick = 0u64;

    loop {
        replicated.poll_with_timeout(Duration::ZERO);

        for _ in 0..CHANGES_PER_TICK {
            let key = (rng.gen_range(0..ROWS), rng.gen_range(0..COLS));
            if replicated.get().contains_key(&key) && rng.gen_bool(0.15) {
                replicated.apply(MapCommand::Remove(key));
            } else {
                let color = COLORS[rng.gen_range(0..COLORS.len())];
                replicated.apply(MapCommand::Insert(key, Atom::new(color.to_string())));
            }
        }

        replicated.sync_one();

        tick += 1;
        if tick % 20 == 0 {
            println!("tick {:>6} | cells filled: {}", tick, replicated.get().len());
        }

        std::thread::sleep(Duration::from_millis(TICK_MS));
    }
}
