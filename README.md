# Relógio Vetorial

Trabalho de sistemas distribuídos que implementa um canvas gráfico replicado com
consistência eventual e relógios vetoriais. A aplicação mantida é o
`distributed_canvas`, apoiada pela biblioteca reutilizável `vector_clock`.

**Alunos:** Tiago Siqueira e William Kraus

## Estrutura

- `vector_clock`: biblioteca com comunicação TCP entre nós, relógio vetorial,
  log de operações e resolução determinística de conflitos.
- `distributed_canvas`: aplicação gráfica em `egui/eframe` com um canvas 32x32
  replicado entre processos.
- `docs`: FAQ, diagramas de sequência e material de apoio.

## Requisitos

- Rust/Cargo com suporte à edição 2024.
- Portas TCP livres para cada processo executado.

Para compilar a aplicação:

```bash
cargo build -p distributed_canvas
```

## Canvas distribuído

O canvas abre uma janela gráfica para cada nó. Inicie os processos em terminais
separados, usando um endereço local diferente para cada um:

```bash
cargo run --release -p distributed_canvas -- 127.0.0.1:9000
cargo run --release -p distributed_canvas -- 127.0.0.1:9001
```

Na interface:

- Use `New participant` para informar o endereço de outro nó, por exemplo
  `127.0.0.1:9001`, e clique em `Connect`.
- Pinte o canvas selecionando uma cor e arrastando sobre as células.
- A cor branca remove uma célula pintada.
- Use `Sync` para sincronizar manualmente com um participante conectado.
- Ative `Auto-sync` para sincronizar periodicamente; o intervalo é configurado
  em milissegundos.

## Teste de carga do canvas

O binário `stress` executa mudanças aleatórias no mesmo tipo replicado usado pelo
canvas, sem abrir interface gráfica.

Exemplo com dois nós:

```bash
cargo run --release -p distributed_canvas --bin stress -- 127.0.0.1:9100 127.0.0.1:9101
cargo run --release -p distributed_canvas --bin stress -- 127.0.0.1:9101 127.0.0.1:9100
```

## Testes

```bash
cargo test -p vector_clock -p distributed_canvas
```

## Documentação

- [`docs/faq.md`](docs/faq.md): respostas sobre entrada, falha, partição,
  conflitos e limitações do protocolo.
- [`docs/diagramas.md`](docs/diagramas.md): descrição dos diagramas de
  sequência usados para explicar os cenários da FAQ.
