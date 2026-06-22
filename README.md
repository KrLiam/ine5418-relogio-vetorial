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

Para acompanhar um cenário em tempo real, abra uma janela do app para cada nó
visualizado e rode o teste com `--nocapture`:

```bash
cargo run -p distributed_canvas -- 127.0.0.1:9000
cargo run -p distributed_canvas -- 127.0.0.1:9001

SCN_VIEW_BASE=9000 SCN_STEP_SECS=1 \
  cargo test -p distributed_canvas cenario_q1_entrada_novo_no -- --test-threads=1 --nocapture
```

`SCN_STEP_SECS` define o delay fixo entre passos e aceita frações de segundo.
Quando `SCN_VIEW_BASE` está ativo, os nós internos do cenário usam a base
`12000` por padrão para não colidir com as janelas `9000/9001`; sobrescreva com
`SCN_PORT_BASE` se precisar de outra faixa.

## Documentação

- [`docs/faq.md`](docs/faq.md): respostas sobre entrada, falha, partição,
  conflitos e limitações do protocolo.
- [`docs/diagramas.md`](docs/diagramas.md): descrição dos diagramas de
  sequência usados para explicar os cenários da FAQ.
