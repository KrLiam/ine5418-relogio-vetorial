use std::{fmt::Debug, iter::once, time::Duration};

use indexmap::IndexSet;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{clock::VectorClock, group::{TcpGroup, format_id}, state::{LogEntry, LogId, Replicable}};


#[derive(Debug, Serialize, Deserialize)]
pub struct ReplicationData<C> {
    pub timestamp: VectorClock,
    pub delta: Vec<LogEntry<C>>,
    pub conflict_response: bool,
}

// Logs only the number of entries, not the items themselves: under
// simultaneous multi-node conflicts the delta can grow continuously,
// so printing every entry would flood the output.
pub fn format_delta<T>(entries: &[LogEntry<T>]) -> String {
    format!("{} entries", entries.len())
}

/// Replicates `T` with a group of distributed nodes. `T` can be any type
/// as long as it implements `Replicable`.
#[derive(Debug)]
pub struct Replicated<T>
where T: Replicable
{
    data: T,
    group: TcpGroup<ReplicationData<T::Command>>,
    clock: VectorClock,
    /// Last sent (LS) clock.
    /// 
    /// For node `i`, entry `clock_ls[j]` stores the version of the local node `clock[i]` 
    /// present the last time `i` sent a message to `j`.
    clock_ls: VectorClock,
    log: IndexSet<LogEntry<T::Command>>,
    sync_index: usize,
}

impl<T> Replicated<T>
where
    T: Replicable + Debug,
    T::Command: Clone + Debug
{
    /// Initializes the replicated state with the nodes in `group`.
    pub fn new(group: TcpGroup<ReplicationData<T::Command>>) -> Self {
        println!("Init replication with {} members", group.ids().count());

        Self {
            data: Default::default(),
            clock: VectorClock::new(group.ids()),
            clock_ls: VectorClock::new(group.ids()),
            group,
            log: IndexSet::new(),
            sync_index: 0,
        }
    }

    /// Returns a reference to the group.
    pub fn group(&self) -> &TcpGroup<ReplicationData<T::Command>> {
        &self.group
    }

    /// Returns a mutable reference to the group.
    pub fn group_mut(&mut self) -> &mut TcpGroup<ReplicationData<T::Command>> {
        &mut self.group
    }

    pub fn id(&self) -> Uuid {
        self.group.local_id()
    }

    pub fn clock(&self) -> &VectorClock {
        &self.clock
    }

    /// Returns a reference to the log.
    pub fn log(&self) -> &IndexSet<LogEntry<T::Command>> {
        &self.log
    }

    /// Returns a reference to the current state.
    pub fn get(&self) -> &T {
        &self.data
    }

    /// Polls the group for incoming messages and processes them.
    pub fn poll_with_timeout(&mut self, timeout: Duration) {
        self.group.poll_with_timeout(timeout);

        let messages = self.group.read().collect::<Vec<_>>();
        for message in messages {
            self.received(message.sender, message.value);
        }
    }

    /// Apply the command to modify the state and produce local changes.
    pub fn apply(&mut self, command: T::Command) {
        self.apply_many(once(command));
    }

    /// Syncs state with one peer. The chosen peers are cycled through.
    pub fn sync_one(&mut self) {
        let ids = self.group.ids().collect::<Vec<_>>();

        // only contains the local node
        if ids.len() == 1 { return }
        
        loop {
            self.sync_index += 1;
            self.sync_index %= ids.len();

            if let Some(id) = ids.get(self.sync_index) {
                if id == &self.group.local_id() { continue }

                self.sync_with(*id);
                break
            }
        }
    }

    /// Syncs state with all peers.
    pub fn sync_all(&mut self) {
        let ids = self.group.ids().collect::<Vec<_>>();
        for id in ids {
            if id == self.group.local_id() { continue }

            self.sync_with(id);
        }
    }

    /// Syncs state with peer `id`.
    pub fn sync_with(&mut self, id: Uuid) {
        self.send(id);
    }

    /// Apply the commands to modify the state and produce local changes.
    pub fn apply_many(&mut self, commands: impl Iterator<Item=T::Command>) {
        let local_id = self.group.local_id();

        for command in commands {
            self.clock.increment(local_id);
            
            let mut entry = LogEntry {
                id: LogId {
                    sender: self.group.local_id(),
                    number: self.clock.get(&local_id),
                },
                timestamp: self.clock.clone(),
                command,
            };

            println!("{} | {} applied {} {:?}", format_id(local_id), entry.timestamp, entry.id, entry.command);
            
            self.data.apply_log(once(&mut entry));
            self.log.insert(entry);
        }
    }

    /// Sends a log delta to node `id`.
    fn send(&mut self, id: Uuid) {
        // version of the local counter when last sent to `id`
        let last_sent = self.clock_ls.get(&id);

        // get all log entries which the local node's counter in the timestamp
        // is greater than the last sent value
        let mut delta = vec![];
        for entry in &self.log {
            if last_sent < entry.timestamp.get(&self.id()) {
                delta.push(entry.clone());
            }
        }

        if delta.is_empty() {
            // println!("Up to date with {}, last sent was {   }, now is {}", last_sent, self.clock.get(&self.id()), id);
            return
        }

        self.clock.increment(self.id());
        
        println!("{} | {} send to {} delta {}", format_id(self.id()), self.clock, format_id(id), format_delta(&delta));

        let data = ReplicationData {
            timestamp: self.clock.clone(),
            delta,
            conflict_response: false,
        };
        self.group.send(id, data);

        self.clock_ls.set(id, self.clock.get(&self.id()));
    }

    fn send_conflict_response(
        &mut self,
        id: Uuid,
        local_delta: &[LogEntry<T::Command>],
    ) {
        self.clock.increment(self.id());

        println!("{} | {} sent conflict response to {} delta {}", format_id(self.id()), self.clock, format_id(id), format_delta(local_delta));
        
        let data = ReplicationData {
            timestamp: self.clock.clone(),
            delta: local_delta.iter().cloned().collect(),
            conflict_response: true,
        };
        self.group.send(id, data);

        self.clock_ls.set(id, self.clock.get(&self.id()));
    }

    fn received(&mut self, sender: Uuid, mut msg: ReplicationData<T::Command>) {
        let local_id = self.group.local_id();
        println!("{} | {} received from {} {} delta {}", format_id(local_id), self.clock, format_id(sender), msg.timestamp, format_delta(&msg.delta));

        // check for received entries that are already in the log
        //
        // if log_i is Some, it is the highest index in the log which log[i..]
        // contains all repeated entries in the received delta
        let mut log_i = None;
        for entry in &msg.delta {
            if let Some(entry_i) = self.log.get_index_of(entry) {
                if matches!(log_i, None) || Some(entry_i) < log_i {
                    log_i = Some(entry_i);
                }
            }
        }

        // discard entries in delta that are already in the log
        // and are in the beginning of the delta in the exact same order
        let mut delta_discard_i = 0;
        if let Some(local_i) = log_i {
            let local = &self.log[local_i..];
            for (l, r) in local.iter().zip(&msg.delta) {
                if l.id == r.id {
                    delta_discard_i += 1;
                }
                else {
                    break
                }
            }
        }
        if delta_discard_i > 0 {
            let discarded = msg.delta.drain(0..delta_discard_i);
            let fmt = format_delta(&discarded.collect::<Vec<_>>());
            println!("{} | discarded {} from delta, applied last", format_id(self.id()), fmt);
        }

        if msg.delta.is_empty() {
            return
        }

        // advance
        if self.clock < msg.timestamp {
            self.received_advance(sender, msg, log_i);
        }
        // conflict
        else if !(self.clock < msg.timestamp) && !(msg.timestamp < self.clock) {
            self.received_conflict(sender, msg, log_i);
        }
    }

    fn received_advance(
        &mut self,
        sender: Uuid,
        mut msg: ReplicationData<T::Command>,
        log_i: Option<usize>,
    ) {
        let n = self.log.len();
        let log_i = log_i.unwrap_or(n);

        // should merge the log and the delta
        let delta = if log_i < n {
            let local_delta: &mut Vec<LogEntry<<T as Replicable>::Command>> = &mut self.log[log_i..].iter()
                .cloned()
                .collect::<Vec<_>>();
            let remote_delta = &mut msg.delta[..];
            let merged = self.data.resolve(local_delta, remote_delta);

            self.log.drain(log_i..); // the merged delta is appended below

            merged
        }
        // can simply append the entries
        else {
            self.data.apply_log(msg.delta.iter_mut());

            msg.delta
        };

        // update local clock
        self.clock.merge(&msg.timestamp);
        // increment otherwise it will increment for each entry below
        if delta.is_empty() {
            self.clock.increment(self.id());
        }

        // update log
        for entry in delta.clone() {
            self.clock.increment(self.id());
            self.log.insert(LogEntry {
                id: entry.id,
                timestamp: self.clock.clone(),
                command: entry.command
            });
        }

        if log_i < n {
            println!(
                "{} | {} reordered and applied delta from {} {}",
                format_id(self.id()),
                self.clock,
                format_id(sender),
                format_delta(&delta)
            );
        }
        else {
            println!(
                "{} | {} applied changes received from {}, appended {}",
                format_id(self.id()),
                self.clock,
                format_id(sender),
                format_delta(&delta)
            );
        }
    }

    fn received_conflict(
        &mut self,
        sender: Uuid,
        mut msg: ReplicationData<T::Command>,
        log_i: Option<usize>,
    ) {
        // identify desync point
        let desync_version = msg.timestamp.get(&self.id()) + 1;
        
        // get the index in local log of the first desync entry
        let desync_i = self.log.iter()
            .position(|entry| desync_version <= entry.timestamp.get(&self.id()))
            .unwrap_or(self.log.len());
        // use whatever is the lowest index
        let log_i = match log_i {
            Some(i) => i.min(desync_i),
            None => desync_i,
        };

        let mut local_delta: Vec<_> = self.log.iter().skip(log_i).cloned().collect();
        let local_delta: &mut [LogEntry<T::Command>] = &mut local_delta;

        // get divergent remote state
        let remote_delta: &mut [LogEntry<T::Command>]  = &mut msg.delta;
        
        println!("{} | resolving conflict. local={}, remote={}", format_id(self.id()), format_delta(local_delta), format_delta(remote_delta));

        // notify sender unless the message was already a conflict response.
        // this prevents nodes from ping ponging sync messages if both are constantly desyncing
        if !msg.conflict_response {
            self.send_conflict_response(sender, local_delta);
        }

        // resolve conflict, update state and get merged log entries.
        let mut merged_delta = self.data.resolve(local_delta, remote_delta);
        
        // update local clock
        self.clock.merge(&msg.timestamp);
        // increment otherwise it will increment for each entry below
        if merged_delta.is_empty() {
            self.clock.increment(self.id());
        }
        
        // update clock_lu
        
        // update log
        self.log.drain(log_i..);
        for entry in &mut merged_delta {
            // for each entry, increment local counter
            self.clock.increment(self.id());
            entry.timestamp = self.clock.clone();
            self.log.insert(entry.clone());
        }
        println!("{} | {} applied merged delta from {} {}", format_id(self.id()), self.clock, format_id(sender), format_delta(&merged_delta));
    }
}


#[cfg(test)]
mod tests {
    use std::{fmt::Debug, net::SocketAddr, thread::sleep, time::Duration};

    use serde::{Deserialize, Serialize};
use uuid::Uuid;

    use crate::{group::{TcpGroup, format_id}, replication::{Replicated, ReplicationData}, state::Replicable, types::{Counter, CounterCommand, Map, MapCommand}};

    fn poll_groups<T>(nodes: &mut Vec<TcpGroup<T>>, rep: usize)
    where T: Serialize + for<'de> Deserialize<'de>
    {
        for _ in 0..rep {
            for node in nodes.iter_mut() {
                node.poll_nonblocking();
            }
            sleep(Duration::from_millis(1));
        }
    }

    fn poll_replicas<'a, T: 'a>(nodes: &mut Vec<Replicated<T>>, rep: usize)
    where
        T: Replicable + Debug,
        T::Command: Debug + Clone
    {
        for _ in 0..rep {
            for node in nodes.iter_mut() {
                node.poll_with_timeout(Duration::ZERO);
            }
            sleep(Duration::from_millis(1));
        }
    }

    fn init_replicas<T>(addresses: Vec<&'static str>) -> Vec<Replicated<T>>
    where
        T: Replicable + Debug,
        T::Command: Debug + Clone
    {
        let mut groups: Vec<TcpGroup<ReplicationData<T::Command>>> = vec![];
        
        let mut addresses = addresses.iter()
            .map(|addr| addr.parse::<SocketAddr>().unwrap())
            .collect::<Vec<_>>();

        addresses.sort();
    
        for (i, &addr) in addresses.iter().enumerate() {
            let id = Uuid::from_u128(i as u128);
            let group = TcpGroup::new_with_id(addr, id);
            groups.push(group);
        }

        poll_groups(&mut groups, 10);
        
        for i in 0..addresses.len() {
            let nodes = addresses.iter().rev().skip(addresses.len() - i - 1).cloned();
            groups[i].add_nodes(nodes);
        }

        poll_groups(&mut groups, 10);

        // for group in &mut groups {
        //     print!("{} | ", group.local_addr());
        //     for peer in group.peers() {
        //         let c = if peer.id().is_some() { "connected" } else { "not connected" };
        //         print!("{}={c}, ", peer.addr());
        //     }
        //     println!("");
        // }
        
        let mut replicas = Vec::new();
        for group in groups {
            let relica = Replicated::new(group);
            replicas.push(relica);
        }

        replicas
    }

    #[test]
    fn simple_sync_3_nodes() {
        let mut r = init_replicas::<Counter>(vec![
            "127.0.0.1:8000",
            "127.0.0.1:8001",
            "127.0.0.1:8002",
        ]);

        r[0].apply(CounterCommand::Increment(1));
        r[0].sync_all();

        poll_replicas(&mut r, 10);

        println!("Results:");
        for replica in &mut r {
            let counter = replica.get();
            println!("[{}] {}", replica.group().local_addr(), counter.value);
            assert_eq!(counter.value, 1);
        }
    }

    #[test]
    fn conflict_resolution_2_nodes() {
        let mut r = init_replicas::<Counter>(vec![
            "127.0.0.1:8000",
            "127.0.0.1:8001",
        ]);

        r[0].apply(CounterCommand::Increment(1));
        r[1].apply(CounterCommand::Increment(2));

        r[0].sync_all();

        poll_replicas(&mut r, 10);

        println!("Results:");
        for replica in &mut r {
            let counter = replica.get();
            println!("[{}] {}", replica.group().local_addr(), counter.value);
            assert_eq!(counter.value, 3);
        }
    }

    #[test]
    fn conflict_resolution_3_nodes() {
        let mut r = init_replicas::<Counter>(vec![
            "127.0.0.1:8000",
            "127.0.0.1:8001",
            "127.0.0.1:8002",
        ]);

        r[0].apply(CounterCommand::Increment(1));
        r[1].apply(CounterCommand::Increment(2));

        r[0].sync_all();
        r[1].sync_all();

        poll_replicas(&mut r, 10);

        println!("Results:");
        for replica in &mut r {
            let counter = replica.get();
            println!("[{}] {}", replica.group().local_addr(), counter.value);
            assert_eq!(counter.value, 3);
        }
    }

    #[test]
    fn conflict_resolution_preserved_order() {
        let mut r = init_replicas::<Map<i32, Counter>>(vec![
            "127.0.0.1:8000",
            "127.0.0.1:8001",
        ]);
        let id0 = r[0].id();
        let _id1 = r[1].id();

        r[0].apply(MapCommand::Insert(0, Counter::new(0)));
        r[1].apply(MapCommand::Insert(0, Counter::new(1)));

        r[1].sync_with(id0);

        poll_replicas(&mut r, 100);

        println!("Results:");
        for replica in &mut r {
            let map = replica.get();
            println!("[{}] {} | {:?} {}", replica.group().local_addr(), format_id(replica.id()), map.get(&0), replica.clock());
        }
        for replica in &mut r {
            let map = replica.get();
            assert_eq!(map.get(&0).unwrap().value, 1);
        }
    }
}