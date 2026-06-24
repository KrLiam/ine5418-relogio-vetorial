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

Q9 Por que múltiplos conflitos simultâneos fazem o delta crescer continuamente?
Há dois problemas distintos por trás desse sintoma. O primeiro é uma limitação da implementação atual da reconciliação;
o segundo é uma limitação inerente aos relógios vetoriais.


Q9 Como o nó sabe quais entradas ele tem que enviar pro outro nó?
O nó guarda o valor do seu contador presente na última vez que ele se comunicou com o nó remoto, e aí ele manda as 
entradas que possuem um valor maior do que esse valor que ele guardou. 

## Análise das Limitações e Justificativa de Escopo

### Limitação da Implementação

Existe um problema estrutural no algoritmo de resolução de conflitos porque cada entrada mesclada é reetiquetada com 
o relógio local. Como o campo de timestamp da entrada acaba sendo sobrescrito pelo relógio do nó local, o metadado 
armazenado deixa de refletir a causa real do evento. Esse comportamento faz com que o cálculo do ponto de 
dessincronização regrida continuamente, forçando a cauda divergente a englobar um histórico que já havia sido mesclado 
antes, o que faz o delta crescer a cada nova rodada.

Esse cenário piora com o reenvio da resposta de conflito. Embora o protocolo consiga convergir quando existem apenas
dois nós envolvidos, o cenário muda drasticamente com três ou mais nós conflitando antes de a rede estabilizar. 
Nesses casos, a mesclagem perde a idempotência no nível do protocolo e o sistema simplesmente não atinge um ponto fixo.

A correção ideal para esse comportamento seria tornar a mesclagem estritamente idempotente, comutativa e associativa. 
Para isso, o sistema deveria derivar a ordem total das mensagens apenas a partir do identificador imutável do log, 
o qual a função de desempate já ordena de forma determinística, interrompendo completamente a reetiquetagem dos 
timestamps. Na prática, essa mudança equivale a tratar o log como um tipo de dado replicado sem conflitos, o 
que garantiria a consistência eventual forte independentemente do volume de conflitos simultâneos na rede.

### Limitação Inerente

Mesmo que a reconciliação dos logs seja corrigida, o sistema enfrenta uma barreira teórica intransponível com o 
modelo atual. O relógio vetorial precisa guardar um contador por nó, o que faz seu tamanho crescer de forma linear 
em relação ao número de participantes. Em um cenário com entrada e saída dinâmica de nós, esses contadores nunca são 
recuperados e o log de operações jamais é podado.

Esse custo de armazenamento é comprovadamente irredutível para relógios vetoriais exatos, uma vez que a literatura 
científica já demonstrou a necessidade matemática de n dimensões para caracterizar com precisão a causalidade entre n 
processos. Embora a literatura ofereça alternativas robustas, como relógios de árvore de intervalos para membros 
dinâmicos, vetores de versão pontilhados para metadados limitados ou relógios matriciais para identificar o 
conhecimento global e podar o log com segurança, a substituição da arquitetura atual por qualquer uma dessas opções 
demandaria um esforço de engenharia que representa um trabalho totalmente à parte.

### Justificativa de Escopo

Como a correção definitiva dessas falhas exige tanto o reprojeto da reconciliação para transformá-la em um tipo de dado
replicado sem conflitos quanto a troca do relógio vetorial por uma alternativa de metadados limitados, essas mudanças 
profundas fogem do escopo planejado para este trabalho atual.

Como uma medida de mitigação imediata para viabilizar o funcionamento do sistema, os logs foram modificados para exibir 
apenas a quantidade de entradas contidas na cauda divergente em vez de listar os itens individualmente. Essa alteração 
visual e de diagnóstico evita que a saída do terminal ou dos arquivos de depuração cresça sem controle, embora o 
comportamento lógico e as limitações do protocolo permaneçam exatamente os mesmos.