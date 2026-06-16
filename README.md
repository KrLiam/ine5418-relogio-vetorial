
# Como executar a aplicação

```bash
cargo run --release -p data_base --local <port> --peers <port_1> <port_2> ... <port_n>
```

##

O exemplo abaixo executa o banco de dados distribuído em três nós.

```bash
cargo run --release -p data_base --local 8000 --peers 8001 8002
cargo run --release -p data_base --local 8001 --peers 8000 8002
cargo run --release -p data_base --local 8002 --peers 8000 8001
```
