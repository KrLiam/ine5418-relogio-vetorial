use std::collections::VecDeque;
use std::io::{ErrorKind, Read};
use std::iter::once;
use std::time::Duration;
use std::{collections::HashMap, io::Write};
use std::net::SocketAddr;
use indexmap::{IndexSet, indexset};
use mio::{Events, Interest, Poll, Token, net::{TcpListener, TcpStream}};
use socket2::{Domain, Protocol, Socket, Type};
use uuid::Uuid;

use serde::{Deserialize, Serialize};

pub fn format_id(v: Uuid) -> String {
    let uuid_str = v.to_string();
    
    let trimmed = uuid_str.trim_start_matches(|c| c == '0' || c == '-');
    
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}


/// Helper to create a Mio TcpListener with port reuse enabled
fn create_listener(addr: SocketAddr) -> std::io::Result<TcpListener> {
    let domain = Domain::for_address(addr);
    let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
    
    socket.set_reuse_address(true)?;
    socket.set_reuse_port(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&addr.into())?;
    socket.listen(128)?;
    
    let std_listener: std::net::TcpListener = socket.into();
    Ok(TcpListener::from_std(std_listener))
}

/// Helper to create an outbound Mio TcpStream originating from the listening port
fn connect_stream(local_addr: SocketAddr, peer_addr: SocketAddr) -> std::io::Result<TcpStream> {
    let domain = Domain::for_address(local_addr);
    let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
    
    socket.set_reuse_address(true)?;
    socket.set_reuse_port(true)?;
    socket.set_nonblocking(true)?;
    let _ = socket.bind(&local_addr.into());
    if let Err(e) = socket.connect(&peer_addr.into()) {
        let is_in_progress =
            e.raw_os_error() == Some(115)
            || e.raw_os_error() == Some(36)
            || e.kind() == ErrorKind::WouldBlock;
        if !is_in_progress {
            return Err(e);
        }
    }

    let std_stream: std::net::TcpStream = socket.into();
    Ok(TcpStream::from_std(std_stream))
}


/// Defines the state of the connection with a peer
#[derive(Debug, Default)]
pub enum PeerState {
    #[default]
    Closed,
    Connecting,
    Handshaking,
    Connected(Uuid),
    Failed(std::io::Error),
}

/// Stores data about a peer connection
#[derive(Debug)]
pub struct Peer<M> {
    /// The socket address this peer is bound to
    addr: SocketAddr,
    /// The state of the connection with this peer
    state: PeerState,
    /// The stream with this peer
    stream: TcpStream,
    /// Messages that still need to be sent
    send_buffer: VecDeque<ControlMessage<M>>,
    /// Data read from the stream
    read_buffer: Vec<u8>,
}

impl<M> Peer<M> {
    /// Returns the socket address of this peer.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Returns the state of the connection with this peer.
    pub fn state(&self) -> &PeerState {
        &self.state
    }

    /// Returns the UUID of this peer, if connected.
    pub fn id(&self) -> Option<Uuid> {
        match &self.state {
            PeerState::Connected(id) => Some(*id),
            _ => None,
        }
    }

    /// Returns a formatted value of the peer's UUID. If not connected, returns `?`.
    pub fn id_fmt(&self) -> String {
        match &self.state {
            PeerState::Connected(id) => id.to_string(),
            _ => "?".to_owned(),
        }
    }
}

/// A message with generic data `D` received from a peer.
#[derive(Debug, Clone)]
pub struct Message<D> {
    pub sender: Uuid,
    pub value: D,
}

/// Internal message that is used by the `TcpGroup` struct for P2P communication.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ControlMessage<D> {
    /// Handshake message
    Handshake {
        /// The UUID of the sender
        sender_id: Uuid,
        /// Whether the receiver should send a response handshake
        requires_response: bool,
    },
    /// Generic exchanged data
    Data { data: D },
}

/// A node in a P2P communication group.
#[derive(Debug)]
pub struct TcpGroup<D> {
    /// The randomly generated id of the local node
    local_id: Uuid,
    /// The socket address of the local node
    local_addr: SocketAddr,
    /// The listener for incoming connections
    listener: TcpListener,
    /// The [mio] poll instance
    poll: Poll,
    /// The next token to use in the poller registry
    next_token: usize,

    /// Whether this group should accept new connections
    locked: bool,
    /// The set of known nodes in the group
    nodes: IndexSet<SocketAddr>,
    /// The registered peers in the group
    peers: HashMap<Token, Peer<D>>,
    /// Maps peer UUIDs to their respective polling tokens
    id_to_token: HashMap<Uuid, Token>,
    
    /// Event buffer used in polling
    events: Events,
    /// The ready-to-read messages received from peers
    received: Vec<Message<D>>,
}

impl<M> TcpGroup<M>
where M: Serialize + for<'de> Deserialize<'de> {
    pub fn new(local_addr: SocketAddr) -> Self {
        let local_id = Uuid::new_v4();
        Self::new_with_id(local_addr, local_id)
    }

    pub fn new_with_id(local_addr: SocketAddr, local_id: Uuid) -> Self {
        let poll = Poll::new().expect("Failed to create Poll instance");
        
        let mut listener = create_listener(local_addr)
            .expect("Failed to bind listener {local_addr}");
        poll.registry().register(&mut listener, Token(0), Interest::READABLE)
            .expect("Failed to register listener {local_addr}");
        println!("Listening on {local_addr} ({local_id})");

        Self {
            local_id,
            local_addr,
            listener,
            poll,
            nodes: indexset![local_addr],
            locked: false,
            next_token: 0,
            peers: HashMap::new(),
            id_to_token: HashMap::new(),
            events: Events::with_capacity(1024),
            received: Vec::new(),
        }
    }

    /// Returns the address of the local node.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns the id of the local node.
    pub fn local_id(&self) -> Uuid {
        self.local_id
    }

    /// Returns the UUID of the peer with address `addr`.
    pub fn peer_id(&self, addr: SocketAddr) -> Option<Uuid> {
        let peer = self.peers.values().find(|peer| peer.addr == addr)?;
        let PeerState::Connected(id) = &peer.state else { return None };
        Some(*id)
    }

    pub fn peers(&self) -> impl Iterator<Item=&Peer<M>> {
        self.peers.values()
    }

    /// Returns the `Uuid`s of all nodes currently in the `Connected` state.
    pub fn ids(&self) -> impl Iterator<Item=Uuid> {
        let peers = self.peers.values().filter_map(|peer| peer.id());
        once(self.local_id).chain(peers)
    }

    // /// Returns the list of peer ids in ascending order.
    // pub fn order(&self) -> Vec<Uuid> {
    //     let mut vec = self.peers()
    //         .map(|peer| peer.id())
    //         .filter(|id| id.is_some())
    //         .map(|id| id.unwrap())
    //         .collect::<Vec<_>>();

    //     vec.push(self.local_id);

    //     vec.sort();

    //     vec
    // }

    // /// Returns the index of the local node in the sorted list of group members.
    // pub fn local_index(&self) -> usize {
    //     let order = self.order();

    //     order.iter()
    //         .position(|id| id == &self.local_id)
    //         .unwrap()
    // }

    /// Adds a new node to the group.
    pub fn add_node(&mut self, node_addr: SocketAddr) {
        if self.locked { return }

        self.init_node_stream(node_addr, None);
    }

    /// Adds multiple nodes to the group.
    pub fn add_nodes(&mut self, node_addrs: impl Iterator<Item=SocketAddr>) {
        if self.locked { return }

        for addr in node_addrs {
            self.add_node(addr);
        }
    }

    /// Locks the group and prevents new nodes from being added.
    pub fn lock(&mut self) {
        self.locked = true;
    }

    /// Sends `data` to node with id `dest`.
    pub fn send(&mut self, dest: Uuid, data: M) -> bool {
        let Some(&token) = self.id_to_token.get(&dest) else { return false };
        let message = ControlMessage::Data { data };
        self.write_stream(token, message, false)
    }

    /// Consumes and returns all received messages
    pub fn read(&mut self) -> impl Iterator<Item=Message<M>> {
        self.received.drain(..)
    }

    /// Waits until at least one IO event is processed.
    pub fn poll(&mut self) {
        self.poll_with_timeout(Duration::MAX);
    }

    /// Processes pending IO events and immediately returns.
    pub fn poll_nonblocking(&mut self) {
        self.poll_with_timeout(Duration::ZERO);
    }

    /// Waits until at least one IO event is processed or `timeout` has elapsed.
    pub fn poll_with_timeout(&mut self, timeout: Duration) {
        self.poll.poll(&mut self.events, Some(timeout)).expect("Failed to poll for events");

        let events = self.events.iter().cloned().collect::<Vec<_>>();

        for event in events {
            match event.token() {
                Token(0) => {
                    loop {
                        match self.listener.accept() {
                            Ok((stream, addr)) => {
                                if self.locked && !self.nodes.contains(&addr) {
                                    println!("Rejected connection from {}", addr);
                                    continue
                                }
                                match self.init_node_stream(addr, Some(stream)) {
                                    None => {
                                        println!("Failed to accept connection from node {}", addr);
                                    },
                                    Some(_) => {
                                        println!("[{}] Accepted connection from node {}", self.local_addr, addr);
                                    }
                                };
                            }
                            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                            Err(e) => {
                                println!("Error accepting connection: {}", e);
                                break;
                            }
                        }
                    }
                },
                token => {
                    let Some(peer) = self.peers.get(&token) else { continue };
                    if let PeerState::Connecting = peer.state {
                        // step 3. wait for writable
                        if !event.is_writable() { continue }

                        // step 4. check for errors
                        match peer.stream.take_error() {
                            Ok(None) => {
                                // step 5. check for address
                                if let Err(e) = peer.stream.peer_addr() {
                                    println!("Failed to validate address of {}: {e}", peer.addr);
                                    continue
                                }

                                // step 6. stream is connected
                                self.handshake(token);
                            }
                            Ok(Some(e)) | Err(e)=> {
                                println!("Got error connecting to {}: {e}", peer.addr);
                                let Some(peer) = self.peers.get_mut(&token) else { continue };
                                peer.state = PeerState::Failed(e);
                                continue
                            },
                        }
                    }

                    let Some(peer) = self.peers.get(&token) else { continue };
                    match &peer.state {
                        PeerState::Closed => {
                            println!("Can not process event from {}, connection is closed.", peer.addr);
                            continue
                        }
                        PeerState::Failed(e) => {
                            println!("Can not process event from {}, connection failed: {e}", peer.addr);
                            continue
                        }
                        _ => {}
                    }

                    if let Ok(Some(error)) = peer.stream.take_error() {
                        println!("Got error from {}: {error}", peer.addr);
                        continue
                    }

                    if event.is_writable() {
                        loop {
                            let Some(peer) = self.peers.get_mut(&token) else { break };
                            let Some(msg) = peer.send_buffer.pop_front() else { break };
                            let success = self.write_stream(token, msg, true);
                            if !success { break }
                        }
                    }

                    if event.is_readable() {
                        self.read_stream(token);
                    }
                }
            };
        }
    }


    /// Generates the next available token for the poller.
    fn next_token(&mut self) -> Token {
        self.next_token += 1;
        Token(self.next_token)
    }

    /// Initializes the connection with peer `addr`.
    /// If `stream` is `None`, an outgoing stream is created.
    fn init_node_stream(
        &mut self,
        addr: SocketAddr,
        mut stream: Option<TcpStream>,
    ) -> Option<Token> {
        if addr == self.local_addr { return None }
        
        self.nodes.insert(addr);

        // Check if a connection with `addr` already exists
        let mut drop_connection = None;
        let existing_connection = self.peers.iter()
            .find(|(_, peer)| peer.addr == addr)
            .map(|(token, _)| token);
        if let Some(token) = existing_connection {
            // possibly, the nodes have two simultaneous connections (A -> B and B -> A).
            //
            // tie-breaker rule:
            // the node with the lowest address drops the outgoing connection;
            // the node with the highest address drops the incoming connection.
            let is_incoming = stream.is_some();
            if is_incoming {
                if self.local_addr > addr {
                    println!("Crossed connection: Dropping incoming from {}", addr);

                    stream = None;

                    // if the outgoing connection either failed or is closed, restart it
                    let peer = self.peers.get(token).unwrap();
                    if let PeerState::Failed(_) | PeerState::Closed = peer.state {
                        drop_connection = Some(token);
                    }
                    else {
                        return None;
                    }
                }
                else {
                    println!("Crossed connection: Dropping outgoing to {}", addr);
                    drop_connection = Some(token);
                }
            }
            // outgoing connection already exists, do nothing
            else {
                return None;
            }
        }

        if let Some(&token) = drop_connection {
            self.remove_node_stream(token, false);
        }

        // step 1. create the TcpStream
        let mut stream = match stream {
            Some(stream) => stream,
            None => {
                println!("[{}] Connecting to node {}", self.local_addr, addr);
                match connect_stream(self.local_addr, addr) {
                    Ok(s) => s,
                    Err(e) => {
                        println!("Failed to connect {} with peer {}: {}", self.local_addr, addr, e);
                        return None;
                    }
                }
            }
        };

        // step 2. register stream with writable interest
        let token = self.next_token();
        self.poll.registry()
            .register(&mut stream, token, Interest::READABLE | Interest::WRITABLE)
            .expect(format!("Failed to register node {}", addr).as_str());

        self.peers.insert(token, Peer {
            state: PeerState::Connecting,
            stream,
            addr,
            send_buffer: VecDeque::new(),
            read_buffer: Vec::new(),
        });

        Some(token)
    }

    fn remove_node_stream(&mut self, token: Token, log: bool) {
        let Some(peer) = self.peers.get_mut(&token) else { return };

        if log {
            if let Some(peer_id) = peer.id() {
                println!("Closed connection with {} ({})", peer_id, peer.addr);
            } else {
                println!("Closed connection with {}", peer.addr);
            }
        }

        if let Some(peer_uuid) = peer.id() {
            self.id_to_token.remove(&peer_uuid).unwrap();
        }
        let _ = self.poll.registry().deregister(&mut peer.stream);

        self.peers.remove(&token);
    }

    /// Sets the connection associated with `token` to handshake state.
    fn handshake(&mut self, token: Token) {
        let Some(peer) = self.peers.get_mut(&token) else { return };
        peer.state = PeerState::Handshaking;

        println!("Sending handshake to {}", peer.addr);
        
        let message = ControlMessage::Handshake {
            sender_id: self.local_id,
            requires_response: true
        };
        self.write_stream(token, message, true);
    }

    fn read_stream(&mut self, token: Token) {                
        let mut buf = [0u8; 4096];
        loop {
            let Some(peer) = self.peers.get_mut(&token) else { return };
            match peer.stream.read(&mut buf) {
                // no more bytes to read, wait next poll
                Err(e) if e.kind() == ErrorKind::WouldBlock => { return }
                // failed to read
                Err(e) => {
                    println!("Error reading message from {}: {}", peer.addr, e);
                    return
                }
                // socket closed
                Ok(0) => {
                    self.remove_node_stream(token, true);
                    return;
                }
                // read n bytes
                Ok(n) => {
                    // println!("Received {n} bytes from {} ({})", peer.addr, peer.id_fmt());
                    peer.read_buffer.extend_from_slice(&buf[..n]);
                    
                    // process received messages
                    loop {
                        let Some(peer) = self.peers.get_mut(&token) else { return };
                        // search for message end (byte 0)
                        let Some(sep_pos) = peer.read_buffer.iter().position(|&b| b == 0) else { break };
                        let mut msg_bytes = peer.read_buffer.drain(..=sep_pos).collect::<Vec<_>>();
                        msg_bytes.pop(); // pop separator
                        if msg_bytes.is_empty() { continue }

                        // println!("Received message from {} ({}) ({} bytes).", peer.addr, peer.id_fmt(), msg_bytes.len());
                        
                        let message: ControlMessage<M> = match serde_json::from_slice(&msg_bytes) {
                            Ok(message) => message,
                            Err(e) => {
                                println!("Error deserializing message from {}: {e}", peer.addr);
                                continue;
                            }
                        };
                        self.received_message(token, message);
                    }

                }
            }
        }
    }

    fn write_stream(
        &mut self,
        token: Token,
        message: ControlMessage<M>,
        push_front: bool,
    ) -> bool {
        let mut bytes = serde_json::to_vec(&message)
            .expect("Failed to serialize message");
        // append byte 0 separator
        bytes.push(0);

        let Some(peer) = self.peers.get_mut(&token) else { return false };

        match peer.stream.write_all(&bytes) {
            Ok(_) => {
                // let json = String::from_utf8_lossy(&bytes[..bytes.len() - 1]);
                // println!("Message sent to node {} ({}): {}", peer.addr, peer.id_fmt(), json);
            },
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                println!("Stream to node {} is not ready for writing, message enqueued", peer.addr);

                if push_front {
                    peer.send_buffer.push_front(message);
                } else {
                    peer.send_buffer.push_back(message);
                }
                return false;
            },
            Err(e) => {
                eprintln!("Failed to write to stream for node {}: {e}", peer.addr);
                return false;
            }
        };

        true
    }

    fn received_message(&mut self, token: Token, message: ControlMessage<M>) {
        let Some(peer) = self.peers.get_mut(&token) else { return };
        let peer_addr = peer.addr;

        match message {
            ControlMessage::Handshake { sender_id, requires_response } => {
                let prev_id = match peer.state {
                    PeerState::Connected(prev_id) => {
                        self.id_to_token.remove(&prev_id);
                        Some(prev_id)
                    }
                    _ => { None }
                };
                peer.state = PeerState::Connected(sender_id);
                self.id_to_token.insert(sender_id, token);

                if prev_id != Some(sender_id) {
                    println!("Established connection with {peer_addr} ({})", peer.id_fmt());
                } 

                if requires_response {
                    let message = ControlMessage::Handshake {
                        sender_id: self.local_id,
                        requires_response: false
                    };
                    self.write_stream(token, message, true);
                }
            },
            ControlMessage::Data { data } => {
                let Some(sender) = self.peer_id(peer_addr) else {
                    // needs to handshake first
                    println!("Received message from {peer_addr} before handshake.");
                    return
                };
                self.received.push(Message { sender, value: data });
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use std::{net::SocketAddr, thread::sleep, time::Duration};
    use uuid::Uuid;

use crate::group::{TcpGroup, format_id};

    fn poll_all<'a>(nodes: &mut [&'a mut TcpGroup<u32>], rep: usize) {
        for _ in 0..rep {
            for node in nodes.iter_mut() {
                node.poll_nonblocking();
            }
            sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn single_connection() {
        let addr1: SocketAddr = "127.0.0.1:8000".parse().unwrap();
        let addr2: SocketAddr = "127.0.0.1:8001".parse().unwrap();

        let mut node1 = TcpGroup::<u32>::new(addr1);
        let mut node2 = TcpGroup::<u32>::new(addr2);

        node1.add_node(addr2);

        poll_all(&mut [&mut node1, &mut node2], 5);

        let peer2 = node1.peer_id(addr2).unwrap();
        let peer1 = node2.peer_id(addr1).unwrap();

        assert_eq!(peer1, node1.local_id);
        assert_eq!(peer2, node2.local_id);
    }

    #[test]
    fn simultaneous_connection() {
        let addr1: SocketAddr = "127.0.0.1:8002".parse().unwrap();
        let addr2: SocketAddr = "127.0.0.1:8003".parse().unwrap();

        let mut node1 = TcpGroup::<u32>::new(addr1);
        let mut node2 = TcpGroup::<u32>::new(addr2);

        node1.add_node(addr2);
        node2.add_node(addr1);

        poll_all(&mut [&mut node1, &mut node2], 5);

        let peer2 = node1.peer_id(addr2).unwrap();
        let peer1 = node2.peer_id(addr1).unwrap();

        assert_eq!(peer1, node1.local_id);
        assert_eq!(peer2, node2.local_id);
    }

    #[test]
    fn message_exchange() {
        let addr1: SocketAddr = "127.0.0.1:8004".parse().unwrap();
        let addr2: SocketAddr = "127.0.0.1:8005".parse().unwrap();

        let mut node1 = TcpGroup::<u32>::new(addr1);
        let mut node2 = TcpGroup::<u32>::new(addr2);

        node1.add_node(addr2);

        poll_all(&mut [&mut node1, &mut node2], 5);

        let peer2 = node1.peer_id(addr2).unwrap();
        node1.send(peer2, 123);

        poll_all(&mut [&mut node1, &mut node2], 50);

        let msgs = node2.read().collect::<Vec<_>>();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].value, 123);
        assert_eq!(msgs[0].sender, node1.local_id);
    }

    #[test]
    fn send_multiple_messages_at_once() {
        let addr1: SocketAddr = "127.0.0.1:8006".parse().unwrap();
        let addr2: SocketAddr = "127.0.0.1:8007".parse().unwrap();

        let mut node1 = TcpGroup::<u32>::new(addr1);
        let mut node2 = TcpGroup::<u32>::new(addr2);

        node1.add_node(addr2);

        poll_all(&mut [&mut node1, &mut node2], 5);

        let peer2 = node1.peer_id(addr2).unwrap();

        for i in 0..10 {
            node1.send(peer2, i);
        }

        poll_all(&mut [&mut node1, &mut node2], 50);

        let msgs = node2.read().collect::<Vec<_>>();
        assert_eq!(msgs.len(), 10);
        for (i, msg) in msgs.iter().enumerate() {
            assert_eq!(msg.sender, node1.local_id);
            assert_eq!(msg.value, i as u32);
        }
    }

    #[test]
    fn test_format_uuid() {
        println!("{}", format_id(Uuid::new_v4()));
        println!("{}", format_id(Uuid::from_u128(3)));
        println!("{}", format_id(Uuid::from_u128(343948239489234324)));
    }
}
