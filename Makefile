# Makefile para o distributed_canvas
#
# Uso:
#   make run node=q1   # abre a GUI de cenários já rodando o cenário q1
#   make run1 .. make run9   # atalhos por cenário (FAQ Q1..Q9)
#   make run0          # três nós vazios em 8000, 8001 e 8002  (font_scale=1.5 p/ fonte maior)
#   make clean         # mata todos os nós da rede
#
# Os cenários q1..q9 rodam o binário `demos`, que reproduz cada caso do FAQ
# (entrada de nó, partição, conflito, etc.). run0 abre nós em branco.

BIN      := distributed_canvas
HOST     := 127.0.0.1
CARGO    := cargo
RUN      := $(CARGO) run --release -p $(BIN) --bin $(BIN) --
DEMOS    := $(CARGO) run --release -p $(BIN) --bin demos --
interval   ?= 3
font_scale ?= 1.0

.PHONY: run clean build $(addprefix run,0 1 2 3 4 5 6 7 8 9)

build:
	$(CARGO) build --release -p $(BIN)

# Cenário qN -> roda o cenário N na GUI de demonstração.
run:
	$(DEMOS) $(node)

run1:
	$(DEMOS) q1
run2:
	$(DEMOS) q2
run3:
	$(DEMOS) q3
run4:
	$(DEMOS) q4
run5:
	$(DEMOS) q5
run6:
	$(DEMOS) q6
run7:
	$(DEMOS) q7
run8:
	$(DEMOS) q8
run9:
	$(DEMOS) q9

# Cenário 0: três nós vazios em 8000, 8001 e 8002.
run0:
	@echo "Cenário q0 -> $(HOST):8000, $(HOST):8001 e $(HOST):8002 (interval=$(interval)s, font_scale=$(font_scale))"
	@$(RUN) $(HOST):8000 $(font_scale) & \
	sleep $(interval); \
	$(RUN) $(HOST):8001 $(font_scale) & \
	sleep $(interval); \
	$(RUN) $(HOST):8002 $(font_scale) & \
	wait

# Mata todos os nós em execução na rede.
clean:
	@echo "Matando nós '$(BIN)'..."
	-@pkill -f "target/release/$(BIN)" 2>/dev/null || true
	-@pkill -f "target/release/demos" 2>/dev/null || true
	@echo "Pronto."
