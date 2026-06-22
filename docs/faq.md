Q1 O que acontece quando um novo nó entra?
O novo nó gera um UUID ainda não visto pelos outros nós. Como a lib utiliza relógios vetorias dinâmicos, quando o novo 
nó envia a primeira mensagem para algum peer já existente, o conflito é detectado e o peer envia todo o seu log para o
novo nó, o que sincroniza o estado do novo nó com o restante da rede. os nós já existentes eventualmente inserem 
um contador para o novo nó em seus relógio vetoriais.

O caso acima descreve o cenário simples, em que o novo nó ainda não possui modificações locais: como seu relógio é
dominado pelo relógio do peer, a sincronização é um avanço (advance) unidirecional e o novo nó apenas anexa todo o log
recebido. No cenário avançado, em que o novo nó já aplicou modificações locais antes de se conectar, os relógios ficam
incomparáveis e a integração ocorre como uma resolução de conflito completa (Q7); O histórico local do novo nó é
mesclado e reordenado com o log da rede via resolve_tie, em vez de uma cópia unidirecional.

Q2 O que acontece se um nó morre?
Como a lib utiliza TCP, os nós identificam que o processo remoto fechou a conexão e param de enviar mensagens a ele. 
Entretanto, atualmente, o contador do nó morto não é removido dos relógios vetoriais, o que exigiria um mecanismo de 
consenso para decretar um nó como morto o que foge do escopo desse trabalho.

Q3 Um nó pode reutilizar um UUID em caso de reinicialização?
Sim, mas para isto funcionar o nó deveria persistir o seu estado anterior (relógio vetorial + dado), porque o seu 
contador para os outros será mantido e os nós não irão reenviar os acontecimentos passados.

Q4 O que acontece se um nó perde conexão?
Este apenas para de sincronizar com os outros nós. Se o nó sem conexão produzir modificações locais em paralelo com o 
restante, este irá apenas temporariamente ficar com um estado divergente do resto da rede. A próxima sincronização irá 
resultar na resolução de conflito entre estes, o que automaticamente corrige as divergências.

Q5 Manter o log de todas as modificações desde o início do programa é um problema?
Sim, eventualmente, o programa pode esgotar a memória ram do computador. A solução para isso seria utilizar os relógios
vetoriais para saber quando todos os nós na rede conhecem um determinado ponto da história e, assim, descartar entradas 
no log antigas que todos os nós já conhecem.

Q6 O que acontece em caso da rede ser particionada?
Irá resultar em dois estados divergentes sendo construídos em paralelo. No momento que a rede voltar ao normal, todos 
os nós irão resolver os conflitos e reordenar os acontecimentos desde o momento da partição, o que eventualmente resulta
num estado imprevisível (dependendo da duração e quantidade de eventos conflitantes), mas consistente entre todos os nós.

Q7 Como ocorre a resolução de conflitos?
Quando um processo recebe uma mensagem com timestamp conflitante em relação a seu relógio local, o nó local calcula o 
delta local (as operações locais conflitantes) e realiza a mesclagem com o delta conflitante recebido. a mesclagem 
acontece da seguinte forma: interpreta-se o delta local e remoto como duas filas. Compara o timestamp da próxima entrada 
da fila local com a próxima entrada da fila remota. Se for comparável, escolhe o que garantidamente aconteceu antes e 
avança a fila da entrada escolhida. Em caso de serem incomparáveis (concorrentes) ou de possuírem timestamps idênticos
(caso raro, mas tratado da mesma forma pela função resolve_tie), escolhe a entrada que tenha o remetente de 
menor UUID. Se for do mesmo remetente, escolhe a entrada de menor número sequencial. Repete este processo até 
uma das filas ficar vazia, escolhendo as entradas restantes em ordem.

Q8 O que acontece se um nó morre e volta?
Se este não persistir o seu estado anterior, deverá escolher uma nova UUID. Por causa disso, os outros nós interpretam
como um novo nó e mandam todo o histórico de mudanças para este sincronizar seu estado.