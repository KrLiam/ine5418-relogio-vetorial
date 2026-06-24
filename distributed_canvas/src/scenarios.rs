//! Cenários de demonstração que reproduzem, passo a passo, cada caso do FAQ
//! (Q1..Q9) e dos slides.
//!
//! Cada cenário cria vários nós `Replicated<Canvas>` no mesmo processo (cada um
//! com seu próprio `TcpGroup` em uma porta local) e descreve uma lista de passos.
//! Os passos podem ser executados um a um (demo na GUI) ou todos de uma vez
//! (testes de integração). A própria biblioteca `vector_clock` já imprime no
//! terminal cada `apply`, envio, recebimento, conflito e mesclagem, então o log
//! aparece sozinho ao rodar.

use std::net::SocketAddr;
use std::time::Duration;

use uuid::Uuid;
use vector_clock::{
    group::{PeerState, TcpGroup, format_id},
    replication::Replicated,
    types::{Atom, Map, MapCommand},
};

/// Estado replicado: uma grade de células coloridas, igual ao app.
pub type Canvas = Map<(usize, usize), Atom<String>>;

const DEFAULT_PORT_BASE: u16 = 9000;
const VIEW_MODE_PORT_BASE: u16 = 12000;

fn env_u16(name: &str) -> Option<u16> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|p| *p > 0)
}

/// Porta base dos cenários, lida de `SCN_PORT_BASE`.
/// Com `SCN_PORT_BASE=12000`, a porta padrão `9001` vira `12001`.
/// Se `SCN_VIEW_BASE` estiver ativo e `SCN_PORT_BASE` não for informado, usa
/// `12000` para não disputar as portas das janelas externas (ex.: 9000/9001).
fn env_port_base() -> Option<u16> {
    env_u16("SCN_PORT_BASE").or_else(|| env_u16("SCN_VIEW_BASE").map(|_| VIEW_MODE_PORT_BASE))
}

fn scenario_addr(addr: &str) -> SocketAddr {
    let mut addr: SocketAddr = addr.parse().expect("endereço inválido");
    let Some(base) = env_port_base() else {
        return addr;
    };

    let offset = addr
        .port()
        .checked_sub(DEFAULT_PORT_BASE)
        .expect("porta padrão do cenário abaixo de 9000");
    let port = base as u32 + offset as u32;
    assert!(
        port <= u16::MAX as u32,
        "SCN_PORT_BASE alto demais para remapear portas"
    );
    addr.set_port(port as u16);
    addr
}

/// Delay fixo entre passos, lido de `SCN_STEP_SECS` (aceita fração, ex.: 1.5).
/// `SCN_STEP_DELAY_SECS` também é aceito como alias mais explícito.
/// Sem a variável vale 0, então a suíte normal continua rápida.
fn env_step_delay() -> Duration {
    ["SCN_STEP_SECS", "SCN_STEP_DELAY_SECS"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok())
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|s| *s > 0.0)
        .map_or(Duration::ZERO, Duration::from_secs_f64)
}

/// Porta base das janelas de visualização, lida de `SCN_VIEW_BASE`.
/// Com `SCN_VIEW_BASE=9000`, o nó de índice `i` espelha na janela `9000 + i`.
/// Sem a variável, roda headless (só terminal).
fn env_view_base() -> Option<u16> {
    env_u16("SCN_VIEW_BASE")
}

fn viewer_addr(base: u16, index: usize) -> SocketAddr {
    let port = base as usize + index;
    assert!(
        port <= u16::MAX as usize,
        "SCN_VIEW_BASE alto demais para a quantidade de nós do cenário"
    );
    format!("127.0.0.1:{port}").parse().unwrap()
}

fn assert_no_viewer_port_collision(base: u16, nodes: &[Node]) {
    let last = base as usize + nodes.len().saturating_sub(1);
    for node in nodes {
        let port = node.addr.port() as usize;
        assert!(
            port < base as usize || port > last,
            "porta interna {} do cenário colide com uma janela externa; \
             use SCN_PORT_BASE=12000 ou remova a colisão com SCN_VIEW_BASE",
            node.addr
        );
    }
}

/// Um participante do cenário. `rep` vira `None` quando o nó "morre".
pub struct Node {
    pub label: &'static str,
    pub addr: SocketAddr,
    pub id: Uuid,
    pub rep: Option<Replicated<Canvas>>,
}

impl Node {
    fn new(label: &'static str, addr: &str, idx: u128) -> Self {
        let addr = scenario_addr(addr);
        let id = Uuid::from_u128(idx);
        let rep = Replicated::new(TcpGroup::new_with_id(addr, id));
        Node {
            label,
            addr,
            id,
            rep: Some(rep),
        }
    }
}

/// Operação atômica de um passo. É `Copy` para poder ser lida do vetor de passos
/// sem mover, mantendo `nodes` livre para empréstimo mutável.
#[derive(Clone, Copy)]
pub enum Op {
    /// Apenas narração, não muda estado.
    Note,
    /// `a` passa a conhecer `b` (abre conexão TCP).
    Connect { a: usize, b: usize },
    /// `node` pinta `cell` com `color`.
    Paint {
        node: usize,
        cell: (usize, usize),
        color: &'static str,
    },
    /// `node` apaga `cell`.
    Erase { node: usize, cell: (usize, usize) },
    /// `from` manda seu delta para `to`.
    Sync { from: usize, to: usize },
    /// `node` sincroniza com todos os peers.
    SyncAll { node: usize },
    /// Troca mensagens por `rounds` rodadas (deixa a rede assentar).
    Poll { rounds: usize },
    /// `node` morre (fecha as conexões).
    Kill { node: usize },
    /// `node` volta. Com `new_id`, escolhe um UUID novo; sem, reusa o antigo.
    Restart { node: usize, new_id: bool },
}

pub struct Step {
    pub desc: String,
    pub op: Op,
}

pub struct Scenario {
    pub key: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub nodes: Vec<Node>,
    pub steps: Vec<Step>,
    pub cursor: usize,
    /// Porta base das janelas de visualização (`None` = sem espelhamento).
    view_base: Option<u16>,
    /// Delay fixo aplicado ao fim de cada passo.
    step_delay: Duration,
}

impl Scenario {
    fn new(
        key: &'static str,
        title: &'static str,
        summary: &'static str,
        nodes: Vec<Node>,
    ) -> Self {
        let view_base = env_view_base();
        let step_delay = env_step_delay();
        if let Some(base) = view_base {
            assert_no_viewer_port_collision(base, &nodes);
            let last = base as usize + nodes.len().saturating_sub(1);
            let internal_ports = nodes
                .iter()
                .map(|n| n.addr.port().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            println!(
                "[{}] visualização ligada: abra uma janela do app por nó nas portas {}..{} \
                 (cargo run -p distributed_canvas 127.0.0.1:<porta>); \
                 portas internas do cenário: {}",
                key, base, last, internal_ports
            );
            if !step_delay.is_zero() {
                println!(
                    "[{}] delay entre passos: {:.3}s",
                    key,
                    step_delay.as_secs_f64()
                );
            }
        }
        Scenario {
            key,
            title,
            summary,
            nodes,
            steps: Vec::new(),
            cursor: 0,
            view_base,
            step_delay,
        }
    }

    fn push(&mut self, desc: &str, op: Op) {
        self.steps.push(Step {
            desc: desc.to_string(),
            op,
        });
    }

    /// Executa o próximo passo. Devolve a descrição, ou `None` se acabou.
    pub fn step(&mut self) -> Option<String> {
        if self.cursor >= self.steps.len() {
            return None;
        }
        let op = self.steps[self.cursor].op;
        let desc = self.steps[self.cursor].desc.clone();
        println!(
            "\n=== [{}] passo {}/{}: {} ===",
            self.key,
            self.cursor + 1,
            self.steps.len(),
            desc
        );
        self.apply(op);
        self.cursor += 1;
        // espelha o estado nas janelas (se configurado) e aplica o delay
        self.ensure_viewers();
        self.push_viewers();
        if !self.step_delay.is_zero() {
            std::thread::sleep(self.step_delay);
        }
        Some(desc)
    }

    /// Roda o cenário inteiro e deixa a rede assentar no fim.
    pub fn run_all(&mut self) {
        while self.step().is_some() {}
        self.settle(25);
        self.ensure_viewers();
        self.push_viewers();
    }

    pub fn finished(&self) -> bool {
        self.cursor >= self.steps.len()
    }

    fn apply(&mut self, op: Op) {
        match op {
            Op::Note => {}
            Op::Connect { a, b } => {
                let b_addr = self.nodes[b].addr;
                if let Some(r) = self.nodes[a].rep.as_mut() {
                    r.group_mut().add_node(b_addr);
                }
                self.settle(12);
            }
            Op::Paint { node, cell, color } => {
                if let Some(r) = self.nodes[node].rep.as_mut() {
                    r.apply(MapCommand::Insert(cell, Atom::new(color.to_string())));
                }
            }
            Op::Erase { node, cell } => {
                if let Some(r) = self.nodes[node].rep.as_mut() {
                    if r.get().contains_key(&cell) {
                        r.apply(MapCommand::Remove(cell));
                    }
                }
            }
            Op::Sync { from, to } => {
                let to_id = self.nodes[to].id;
                if let Some(r) = self.nodes[from].rep.as_mut() {
                    r.sync_with(to_id);
                }
                self.settle(12);
            }
            Op::SyncAll { node } => {
                if let Some(r) = self.nodes[node].rep.as_mut() {
                    r.sync_all();
                }
                self.settle(12);
            }
            Op::Poll { rounds } => self.settle(rounds),
            Op::Kill { node } => {
                self.nodes[node].rep = None;
                self.settle(8);
            }
            Op::Restart { node, new_id } => {
                let addr = self.nodes[node].addr;
                let id = if new_id {
                    Uuid::from_u128(900 + node as u128)
                } else {
                    self.nodes[node].id
                };
                self.nodes[node].id = id;
                self.nodes[node].rep = Some(Replicated::new(TcpGroup::new_with_id(addr, id)));
                self.settle(8);
            }
        }
    }

    /// Faz todos os nós vivos trocarem mensagens por `rounds` rodadas.
    fn settle(&mut self, rounds: usize) {
        for _ in 0..rounds {
            for node in self.nodes.iter_mut() {
                if let Some(r) = node.rep.as_mut() {
                    r.poll_with_timeout(Duration::ZERO);
                }
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// Conecta cada nó vivo à sua janela de visualização, na porta
    /// `view_base + índice`. Sem `SCN_VIEW_BASE`, não faz nada.
    fn ensure_viewers(&mut self) {
        let Some(base) = self.view_base else { return };
        for (i, node) in self.nodes.iter_mut().enumerate() {
            if let Some(r) = node.rep.as_mut() {
                let vaddr = viewer_addr(base, i);
                if r.group().peer_id(vaddr).is_none() {
                    r.group_mut().add_node(vaddr);
                }
            }
        }
        self.settle(8);
    }

    /// Empurra o estado de cada nó vivo para a sua janela (sync direcionado),
    /// atualizando o canvas em tempo real. Não toca nos outros nós do cenário.
    fn push_viewers(&mut self) {
        let Some(base) = self.view_base else { return };
        for (i, node) in self.nodes.iter_mut().enumerate() {
            if let Some(r) = node.rep.as_mut() {
                let vaddr = viewer_addr(base, i);
                if let Some(vid) = r.group().peer_id(vaddr) {
                    r.sync_with(vid);
                }
            }
        }
        self.settle(6);
    }

    /// Uma única rodada de poll em todos os nós vivos, sem dormir.
    /// A GUI chama isso a cada frame para manter as conexões vivas e receber
    /// mensagens atrasadas entre um passo e outro.
    pub fn tick(&mut self) {
        for node in self.nodes.iter_mut() {
            if let Some(r) = node.rep.as_mut() {
                r.poll_with_timeout(Duration::ZERO);
            }
        }
    }

    // ---- inspeção (usada pela GUI e pelos testes) --------------------------

    pub fn is_alive(&self, i: usize) -> bool {
        self.nodes[i].rep.is_some()
    }

    pub fn node_id_fmt(&self, i: usize) -> String {
        self.nodes[i]
            .rep
            .as_ref()
            .map_or_else(|| "morto".to_string(), |r| format_id(r.id()))
    }

    pub fn clock_str(&self, i: usize) -> String {
        let Some(rep) = self.nodes[i].rep.as_ref() else {
            return "-".to_string();
        };
        // União ordenada de todos os ids conhecidos no cenário, para que cada
        // nó imprima um vetor do mesmo tamanho (0 nas posições ausentes).
        let ids: std::collections::BTreeSet<_> = self
            .nodes
            .iter()
            .filter_map(|n| n.rep.as_ref())
            .flat_map(|r| r.clock().ids())
            .collect();
        let clock = rep.clock();
        let versions: Vec<String> = ids.iter().map(|id| clock.get(id).to_string()).collect();
        format!("[{}]", versions.join(","))
    }

    pub fn log_len(&self, i: usize) -> usize {
        self.nodes[i].rep.as_ref().map_or(0, |r| r.log().len())
    }

    pub fn cell_count(&self, i: usize) -> usize {
        self.nodes[i].rep.as_ref().map_or(0, |r| r.get().len())
    }

    pub fn color_at(&self, i: usize, cell: (usize, usize)) -> Option<String> {
        self.nodes[i]
            .rep
            .as_ref()
            .and_then(|r| r.get().get(&cell).map(|a| a.get().clone()))
    }

    /// Lista de células pintadas do nó `i` (chave + nome da cor).
    pub fn grid(&self, i: usize) -> Vec<((usize, usize), String)> {
        match self.nodes[i].rep.as_ref() {
            None => Vec::new(),
            Some(r) => r.get().iter().map(|(k, v)| (*k, v.get().clone())).collect(),
        }
    }

    /// Estado das conexões do nó `i` (endereço + descrição do estado).
    pub fn peer_states(&self, i: usize) -> Vec<(String, String)> {
        match self.nodes[i].rep.as_ref() {
            None => Vec::new(),
            Some(r) => r
                .group()
                .peers()
                .map(|p| {
                    let st = match p.state() {
                        PeerState::Closed => "fechado".to_string(),
                        PeerState::Connecting => "conectando".to_string(),
                        PeerState::Handshaking => "handshaking".to_string(),
                        PeerState::Connected(u) => format_id(*u),
                        PeerState::Failed(_) => "falhou".to_string(),
                    };
                    (p.addr().to_string(), st)
                })
                .collect(),
        }
    }
}

// =========================================================================
// Catálogo de cenários (um por caso do FAQ)
// =========================================================================

/// Construtores de cada cenário, na ordem dos slides.
pub fn catalog() -> Vec<(&'static str, &'static str, fn() -> Scenario)> {
    vec![
        ("Q1", "Entrada de um novo nó", q1 as fn() -> Scenario),
        ("Q2", "Morte de um nó", q2),
        ("Q3", "Reutilização de UUID", q3),
        ("Q4", "Perda de conexão", q4),
        ("Q5", "Crescimento do log", q5),
        ("Q6", "Partição de rede", q6),
        ("Q7", "Resolução de conflito", q7),
        ("Q8", "Morte e retorno sem estado", q8),
        ("Q9", "Conflitos simultâneos", q9),
    ]
}

fn q1() -> Scenario {
    let mut s = Scenario::new(
        "Q1",
        "Entrada de um novo nó",
        "P já tem histórico. N entra com uma edição local, os relógios ficam incomparáveis e a junção vira resolução de conflito até os dois convergirem.",
        vec![
            Node::new("P", "127.0.0.1:9001", 1),
            Node::new("N", "127.0.0.1:9002", 2),
        ],
    );
    s.push(
        "P pinta (0,0) de Red",
        Op::Paint {
            node: 0,
            cell: (0, 0),
            color: "Red",
        },
    );
    s.push(
        "P pinta (0,1) de Green",
        Op::Paint {
            node: 0,
            cell: (0, 1),
            color: "Green",
        },
    );
    s.push("N entra e conecta em P", Op::Connect { a: 1, b: 0 });
    s.push(
        "N faz uma edição local: (1,0) de Blue",
        Op::Paint {
            node: 1,
            cell: (1, 0),
            color: "Blue",
        },
    );
    s.push(
        "N manda seu delta para P (relógios incomparáveis -> conflito)",
        Op::Sync { from: 1, to: 0 },
    );
    s.push(
        "P devolve o log completo para N",
        Op::Sync { from: 0, to: 1 },
    );
    s.push("rede assenta", Op::Poll { rounds: 20 });
    s
}

fn q2() -> Scenario {
    let mut s = Scenario::new(
        "Q2",
        "Morte de um nó",
        "A, B e C estão sincronizados. B cai; A e C percebem o fim da conexão TCP. O contador de B continua nos relógios.",
        vec![
            Node::new("A", "127.0.0.1:9011", 1),
            Node::new("B", "127.0.0.1:9012", 2),
            Node::new("C", "127.0.0.1:9013", 3),
        ],
    );
    s.push("A conecta em B", Op::Connect { a: 0, b: 1 });
    s.push("A conecta em C", Op::Connect { a: 0, b: 2 });
    s.push("B conecta em C", Op::Connect { a: 1, b: 2 });
    s.push(
        "A pinta (0,0) de Red",
        Op::Paint {
            node: 0,
            cell: (0, 0),
            color: "Red",
        },
    );
    s.push("A sincroniza com todos", Op::SyncAll { node: 0 });
    s.push("rede assenta (todos com (0,0))", Op::Poll { rounds: 15 });
    s.push("B cai", Op::Kill { node: 1 });
    s.push(
        "A e C detectam o fechamento da conexão",
        Op::Poll { rounds: 10 },
    );
    s
}

fn q3() -> Scenario {
    let mut s = Scenario::new(
        "Q3",
        "Reutilização de UUID após reinício",
        "A cai e volta com o MESMO UUID, mas sem estado. Seus eventos novos colidem de id com os antigos e são descartados como duplicados: A e B ficam inconsistentes.",
        vec![
            Node::new("A", "127.0.0.1:9021", 1),
            Node::new("B", "127.0.0.1:9022", 2),
        ],
    );
    s.push("A conecta em B", Op::Connect { a: 0, b: 1 });
    s.push(
        "A pinta (0,0) de Red",
        Op::Paint {
            node: 0,
            cell: (0, 0),
            color: "Red",
        },
    );
    s.push("A sincroniza com B", Op::SyncAll { node: 0 });
    s.push("rede assenta", Op::Poll { rounds: 12 });
    s.push("A cai", Op::Kill { node: 0 });
    s.push(
        "A volta reusando o mesmo UUID, sem estado",
        Op::Restart {
            node: 0,
            new_id: false,
        },
    );
    s.push("A reconecta em B", Op::Connect { a: 0, b: 1 });
    s.push(
        "A pinta (5,5) de Blue (id colide com o antigo)",
        Op::Paint {
            node: 0,
            cell: (5, 5),
            color: "Blue",
        },
    );
    s.push("A tenta sincronizar com B", Op::SyncAll { node: 0 });
    s.push(
        "rede assenta (B descarta o id repetido)",
        Op::Poll { rounds: 15 },
    );
    s
}

fn q4() -> Scenario {
    let mut s = Scenario::new(
        "Q4",
        "Perda de conexão",
        "A e B param de sincronizar e editam em paralelo, ficando com relógios incomparáveis. Na volta, o conflito é resolvido e os dois convergem.",
        vec![
            Node::new("A", "127.0.0.1:9031", 1),
            Node::new("B", "127.0.0.1:9032", 2),
        ],
    );
    s.push("A conecta em B", Op::Connect { a: 0, b: 1 });
    s.push("A perde a conexão (para de sincronizar)", Op::Note);
    s.push(
        "A pinta (0,0) de Red",
        Op::Paint {
            node: 0,
            cell: (0, 0),
            color: "Red",
        },
    );
    s.push(
        "A pinta (0,1) de Red",
        Op::Paint {
            node: 0,
            cell: (0, 1),
            color: "Red",
        },
    );
    s.push(
        "B pinta (1,0) de Blue em paralelo",
        Op::Paint {
            node: 1,
            cell: (1, 0),
            color: "Blue",
        },
    );
    s.push("estados divergem", Op::Poll { rounds: 6 });
    s.push("A volta e sincroniza com B", Op::SyncAll { node: 0 });
    s.push("B sincroniza com A", Op::SyncAll { node: 1 });
    s.push("rede assenta (convergência)", Op::Poll { rounds: 18 });
    s
}

fn q5() -> Scenario {
    let mut s = Scenario::new(
        "Q5",
        "Crescimento do log",
        "Cada edição vira uma entrada no log, que só cresce. A poda (descartar o que todos já conhecem) ainda não é feita: aqui dá para ver o log aumentando.",
        vec![
            Node::new("A", "127.0.0.1:9041", 1),
            Node::new("B", "127.0.0.1:9042", 2),
            Node::new("C", "127.0.0.1:9043", 3),
        ],
    );
    s.push("A conecta em B", Op::Connect { a: 0, b: 1 });
    s.push("A conecta em C", Op::Connect { a: 0, b: 2 });
    s.push("B conecta em C", Op::Connect { a: 1, b: 2 });
    s.push(
        "A pinta (0,0)",
        Op::Paint {
            node: 0,
            cell: (0, 0),
            color: "Red",
        },
    );
    s.push(
        "A pinta (0,1)",
        Op::Paint {
            node: 0,
            cell: (0, 1),
            color: "Green",
        },
    );
    s.push(
        "A pinta (0,2)",
        Op::Paint {
            node: 0,
            cell: (0, 2),
            color: "Blue",
        },
    );
    s.push("A sincroniza com todos", Op::SyncAll { node: 0 });
    s.push(
        "B pinta (1,0)",
        Op::Paint {
            node: 1,
            cell: (1, 0),
            color: "Yellow",
        },
    );
    s.push(
        "B pinta (1,1)",
        Op::Paint {
            node: 1,
            cell: (1, 1),
            color: "Red",
        },
    );
    s.push("B sincroniza com todos", Op::SyncAll { node: 1 });
    s.push(
        "C pinta (2,0)",
        Op::Paint {
            node: 2,
            cell: (2, 0),
            color: "Green",
        },
    );
    s.push(
        "C pinta (2,1)",
        Op::Paint {
            node: 2,
            cell: (2, 1),
            color: "Blue",
        },
    );
    s.push(
        "C pinta (2,2)",
        Op::Paint {
            node: 2,
            cell: (2, 2),
            color: "Yellow",
        },
    );
    s.push("C sincroniza com todos", Op::SyncAll { node: 2 });
    s.push("todos trocam tudo", Op::Poll { rounds: 25 });
    s
}

fn q6() -> Scenario {
    let mut s = Scenario::new(
        "Q6",
        "Partição de rede",
        "Os grupos {A,B} e {C,D} evoluem isolados e divergem. Quando a rede volta, os relógios mostram a concorrência e tudo é reordenado até convergir.",
        vec![
            Node::new("A", "127.0.0.1:9051", 1),
            Node::new("B", "127.0.0.1:9052", 2),
            Node::new("C", "127.0.0.1:9053", 3),
            Node::new("D", "127.0.0.1:9054", 4),
        ],
    );
    s.push("partição 1: A conecta em B", Op::Connect { a: 0, b: 1 });
    s.push("partição 2: C conecta em D", Op::Connect { a: 2, b: 3 });
    s.push(
        "A pinta (0,0) de Red e sincroniza com B",
        Op::Paint {
            node: 0,
            cell: (0, 0),
            color: "Red",
        },
    );
    s.push("A -> B", Op::Sync { from: 0, to: 1 });
    s.push(
        "C pinta (1,1) de Green e sincroniza com D",
        Op::Paint {
            node: 2,
            cell: (1, 1),
            color: "Green",
        },
    );
    s.push("C -> D", Op::Sync { from: 2, to: 3 });
    s.push(
        "dois estados divergentes em paralelo",
        Op::Poll { rounds: 6 },
    );
    s.push("rede volta: A conecta em C", Op::Connect { a: 0, b: 2 });
    s.push("rede volta: B conecta em D", Op::Connect { a: 1, b: 3 });
    s.push("A sincroniza com todos", Op::SyncAll { node: 0 });
    s.push("C sincroniza com todos", Op::SyncAll { node: 2 });
    s.push("B sincroniza com todos", Op::SyncAll { node: 1 });
    s.push("D sincroniza com todos", Op::SyncAll { node: 3 });
    s.push("rede assenta (convergência dos 4)", Op::Poll { rounds: 30 });
    s
}

fn q7() -> Scenario {
    let mut s = Scenario::new(
        "Q7",
        "Resolução de conflito",
        "A e B pintam a MESMA célula ao mesmo tempo. Como nenhum evento causou o outro, o desempate por LogId decide o vencedor de forma igual em todos os nós.",
        vec![
            Node::new("A", "127.0.0.1:9061", 1),
            Node::new("B", "127.0.0.1:9062", 2),
            Node::new("C", "127.0.0.1:9063", 3),
        ],
    );
    s.push("A conecta em B", Op::Connect { a: 0, b: 1 });
    s.push("A conecta em C", Op::Connect { a: 0, b: 2 });
    s.push("B conecta em C", Op::Connect { a: 1, b: 2 });
    s.push(
        "A pinta (0,0) de Red",
        Op::Paint {
            node: 0,
            cell: (0, 0),
            color: "Red",
        },
    );
    s.push(
        "B pinta (0,0) de Blue (mesma célula, concorrente)",
        Op::Paint {
            node: 1,
            cell: (0, 0),
            color: "Blue",
        },
    );
    s.push("A sincroniza com todos", Op::SyncAll { node: 0 });
    s.push("B sincroniza com todos", Op::SyncAll { node: 1 });
    s.push("C sincroniza com todos", Op::SyncAll { node: 2 });
    s.push(
        "rede assenta (todos com a mesma cor)",
        Op::Poll { rounds: 25 },
    );
    s
}

fn q8() -> Scenario {
    let mut s = Scenario::new(
        "Q8",
        "Morte e retorno sem estado",
        "A morre e volta com um UUID NOVO. Para a rede é um participante novo, então recebe de B todo o histórico e se recupera.",
        vec![
            Node::new("A", "127.0.0.1:9071", 1),
            Node::new("B", "127.0.0.1:9072", 2),
        ],
    );
    s.push("A conecta em B", Op::Connect { a: 0, b: 1 });
    s.push(
        "A pinta (0,0) de Red",
        Op::Paint {
            node: 0,
            cell: (0, 0),
            color: "Red",
        },
    );
    s.push(
        "A pinta (0,1) de Green",
        Op::Paint {
            node: 0,
            cell: (0, 1),
            color: "Green",
        },
    );
    s.push("A sincroniza com B", Op::SyncAll { node: 0 });
    s.push("rede assenta (B tem o histórico)", Op::Poll { rounds: 12 });
    s.push("A morre", Op::Kill { node: 0 });
    s.push(
        "A volta com UUID novo, sem estado",
        Op::Restart {
            node: 0,
            new_id: true,
        },
    );
    s.push("A reconecta em B", Op::Connect { a: 0, b: 1 });
    s.push(
        "B manda todo o histórico para o novo A",
        Op::SyncAll { node: 1 },
    );
    s.push("rede assenta (A recuperado)", Op::Poll { rounds: 20 });
    s
}

fn q9() -> Scenario {
    let mut s = Scenario::new(
        "Q9",
        "Conflitos simultâneos",
        "Três nós editam ao mesmo tempo e sincronizam juntos. Os relógios ficam mutuamente
        incomparáveis; com rodadas suficientes ainda convergem, mas o delta circula bastante .",
        vec![
            Node::new("A", "127.0.0.1:9081", 1),
            Node::new("B", "127.0.0.1:9082", 2),
            Node::new("C", "127.0.0.1:9083", 3),
        ],
    );
    s.push("A conecta em B", Op::Connect { a: 0, b: 1 });
    s.push("A conecta em C", Op::Connect { a: 0, b: 2 });
    s.push("B conecta em C", Op::Connect { a: 1, b: 2 });
    s.push(
        "A pinta (0,0) de Red",
        Op::Paint {
            node: 0,
            cell: (0, 0),
            color: "Red",
        },
    );
    s.push(
        "B pinta (1,1) de Green",
        Op::Paint {
            node: 1,
            cell: (1, 1),
            color: "Green",
        },
    );
    s.push(
        "C pinta (2,2) de Blue",
        Op::Paint {
            node: 2,
            cell: (2, 2),
            color: "Blue",
        },
    );
    s.push(
        "A, B e C sincronizam ao mesmo tempo",
        Op::SyncAll { node: 0 },
    );
    s.push("...", Op::SyncAll { node: 1 });
    s.push("...", Op::SyncAll { node: 2 });
    s.push("mais uma rodada de sincronização", Op::SyncAll { node: 0 });
    s.push("...", Op::SyncAll { node: 1 });
    s.push("...", Op::SyncAll { node: 2 });
    s.push("rede assenta (convergência)", Op::Poll { rounds: 35 });
    s
}

// =========================================================================
// Testes unitários de cenário: cada um reproduz um caso e confere o estado final.
// Rode com:  cargo test -p distributed_canvas -- --nocapture --test-threads=1
// =========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn agree(s: &Scenario, nodes: &[usize], cell: (usize, usize)) -> bool {
        let first = s.color_at(nodes[0], cell);
        nodes.iter().all(|&n| s.color_at(n, cell) == first)
    }

    #[test]
    fn cenario_q1_entrada_novo_no() {
        let mut s = q1();
        s.run_all();
        assert_eq!(s.color_at(0, (0, 0)).as_deref(), Some("Red"));
        assert_eq!(s.color_at(1, (1, 0)).as_deref(), Some("Blue"));
        assert_eq!(s.cell_count(0), 3, "P deve ter 3 células");
        assert_eq!(s.cell_count(1), 3, "N deve convergir para 3 células");
        for c in [(0, 0), (0, 1), (1, 0)] {
            assert!(agree(&s, &[0, 1], c), "P e N divergem em {:?}", c);
        }
    }

    #[test]
    fn cenario_q2_morte_de_no() {
        let mut s = q2();
        s.run_all();
        assert_eq!(s.color_at(0, (0, 0)).as_deref(), Some("Red"));
        assert_eq!(s.color_at(2, (0, 0)).as_deref(), Some("Red"));
        assert!(!s.is_alive(1), "B deveria estar morto");
    }

    #[test]
    fn cenario_q3_reuso_de_uuid_inconsistente() {
        let mut s = q3();
        s.run_all();
        // B mantém o evento antigo; o novo de A foi descartado como id repetido.
        assert_eq!(s.color_at(1, (0, 0)).as_deref(), Some("Red"));
        assert_eq!(
            s.color_at(1, (5, 5)),
            None,
            "B não deveria ver a célula nova"
        );
        // O novo A não recuperou o histórico antigo.
        assert_eq!(s.color_at(0, (0, 0)), None, "A novo não deveria ter (0,0)");
        assert_eq!(s.color_at(0, (5, 5)).as_deref(), Some("Blue"));
    }

    #[test]
    fn cenario_q4_perda_de_conexao() {
        let mut s = q4();
        s.run_all();
        assert_eq!(s.cell_count(0), 3);
        assert_eq!(s.cell_count(1), 3);
        for c in [(0, 0), (0, 1), (1, 0)] {
            assert!(agree(&s, &[0, 1], c), "A e B divergem em {:?}", c);
        }
    }

    #[test]
    fn cenario_q5_crescimento_do_log() {
        let mut s = q5();
        s.run_all();
        // 8 edições no total; o log de cada nó deve conter todas.
        assert!(s.log_len(0) >= 8, "log de A = {}", s.log_len(0));
        assert!(s.log_len(1) >= 8, "log de B = {}", s.log_len(1));
        assert!(s.log_len(2) >= 8, "log de C = {}", s.log_len(2));
    }

    #[test]
    fn cenario_q6_particao() {
        let mut s = q6();
        s.run_all();
        for n in [0, 1, 2, 3] {
            assert_eq!(
                s.color_at(n, (0, 0)).as_deref(),
                Some("Red"),
                "nó {} sem (0,0)",
                n
            );
            assert_eq!(
                s.color_at(n, (1, 1)).as_deref(),
                Some("Green"),
                "nó {} sem (1,1)",
                n
            );
        }
    }

    #[test]
    fn cenario_q7_resolucao_de_conflito_deterministica() {
        let mut s = q7();
        s.run_all();
        // Não importa qual cor vence; importa que todos concordem.
        assert!(
            agree(&s, &[0, 1, 2], (0, 0)),
            "nós divergem na célula em conflito"
        );
        assert!(s.color_at(0, (0, 0)).is_some());
    }

    #[test]
    fn cenario_q8_morte_e_retorno() {
        let mut s = q8();
        s.run_all();
        // A voltou com UUID novo e recuperou o histórico de B.
        assert_eq!(s.color_at(0, (0, 0)).as_deref(), Some("Red"));
        assert_eq!(s.color_at(0, (0, 1)).as_deref(), Some("Green"));
    }

    #[test]
    fn cenario_q9_conflitos_simultaneos() {
        let mut s = q9();
        s.run_all();
        for n in [0, 1, 2] {
            assert_eq!(
                s.cell_count(n),
                3,
                "nó {} não convergiu (cells={})",
                n,
                s.cell_count(n)
            );
        }
    }

    #[test]
    fn viewer_externo_recebe_estado() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(AtomicUsize::new(0));
        let (stop_v, seen_v) = (stop.clone(), seen.clone());

        let viewer = std::thread::spawn(move || {
            let addr = scenario_addr("127.0.0.1:9000");
            let mut v: Replicated<Canvas> = Replicated::new(TcpGroup::new(addr));
            while !stop_v.load(Ordering::Relaxed) {
                v.poll_with_timeout(Duration::from_millis(5));
                seen_v.store(v.get().len(), Ordering::Relaxed);
            }
        });

        std::thread::sleep(Duration::from_millis(150));

        let node_addr = scenario_addr("127.0.0.1:19000");
        let mut node: Replicated<Canvas> =
            Replicated::new(TcpGroup::new_with_id(node_addr, Uuid::from_u128(7)));
        let viewer_addr = scenario_addr("127.0.0.1:9000");
        node.group_mut().add_node(viewer_addr);
        for _ in 0..30 {
            node.poll_with_timeout(Duration::ZERO);
            std::thread::sleep(Duration::from_millis(5));
        }

        node.apply(MapCommand::Insert((0, 0), Atom::new("Red".to_string())));
        let vid = node
            .group()
            .peer_id(viewer_addr)
            .expect("viewer não virou peer");
        node.sync_with(vid);

        let mut ok = false;
        for _ in 0..100 {
            node.poll_with_timeout(Duration::ZERO);
            if seen.load(Ordering::Relaxed) >= 1 {
                ok = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        stop.store(true, Ordering::Relaxed);
        viewer.join().unwrap();
        assert!(ok, "viewer externo não recebeu a célula empurrada");
    }
}
