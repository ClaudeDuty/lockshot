# A galeria

Dê um clique duplo no ícone da câmera, ou clique nele com o direito e escolha **Galeria**, e digite a
senha. Nas [Preferências](preferences.md), dá para escolher também um atalho para a galeria.

## Bloqueio

Fechar a janela da galeria a bloqueia. Ela também se bloqueia sozinha depois de alguns minutos sem uso (5,
ou o que você escolher nas Preferências) e quando o computador entra em suspensão. A barra de baixo mostra
a hora do bloqueio.

As capturas são guardadas mesmo com a galeria bloqueada ou fechada.

## Navegar

As capturas ficam agrupadas por dia, com as mais novas primeiro. Cada uma mostra a hora e o tamanho. Um
pequeno lápis marca as que foram [reeditadas](re-editing.md), e **Nova** marca as que chegaram desde a
última vez que você abriu a galeria.

| Para | Faça isto |
| --- | --- |
| Selecionar | Clique. Ctrl soma ou tira uma, Shift seleciona um intervalo, Ctrl+A seleciona todas |
| Abrir | Clique duplo, ou Enter |
| Mudar o tamanho das miniaturas | Ctrl com a roda do mouse |
| Ver mais ações | Clique com o direito |

As capturas são numeradas a partir da mais antiga. Excluir uma renumera as mais novas.

**Tema**, na barra de ferramentas, segue o Windows ou fixa o claro ou o escuro.

## O que dá para fazer com uma captura

| Ação | Atalho | Observações |
| --- | --- | --- |
| **Abrir** | Enter | Numa janela própria. Abra várias para comparar |
| **Copiar** | Ctrl+C | Uma captura por vez |
| **Exportar…** | Ctrl+S | Com uma, você escolhe o arquivo. Com várias, uma pasta, e nenhum arquivo é substituído |
| **Reeditar** | Ctrl+E | Veja [Reeditar uma captura](re-editing.md) |
| **Versões…** | | No menu do botão direito: as versões anteriores de uma captura reeditada |
| **Propriedades** | Alt+Enter | No menu do botão direito: datas, tamanho, monitores, anotações, versões |
| **Excluir…** | Delete | Pergunta antes. Não dá para desfazer |

Os arquivos exportados são PNGs comuns, **sem cifra**.

Excluir só alcança esta galeria. Backups e cópias antigas da pasta dela continuam com a captura.

## O visualizador

Gire a roda do mouse para dar zoom em volta do cursor e arraste com o botão esquerdo para mover a imagem.
As setas esquerda e direita do teclado, ou os botões nas laterais, vão para a captura anterior e a
próxima. **Ajustar** e **100%** ficam na barra de ferramentas, com Copiar, Exportar, Reeditar e Excluir.

## Várias galerias

Você pode ter quantas galerias quiser, em qualquer unidade, cada uma com seu nome e sua senha. Uma delas é
a ativa, que recebe as capturas novas.

- **Escolher qual recebe as capturas:** no menu do ícone da câmera, em **Salvar Capturas em**.
- **Abrir outra:** escolha-a em **Galerias**, na barra de ferramentas. A atual é bloqueada, e a escolhida
  passa a ser a ativa.
- **Nova Galeria…** cria uma, e **Adicionar Galeria Existente…** acrescenta uma a partir da pasta dela, por
  exemplo depois de copiá-la de outro computador.
- **Remover da Lista…** só faz o Lockshot esquecer a galeria. Os arquivos dela ficam onde estão.

Na tela da senha, o mesmo menu está em **Outras Galerias**.

## Avisos

Ao abrir, a galeria confere se os arquivos estão como o Lockshot os deixou.

| Aviso | O que quer dizer |
| --- | --- |
| Capturas foram salvas com a galeria bloqueada | Normal, se foi você que as tirou. Acrescentar uma captura não exige senha, então qualquer pessoa que possa gravar na pasta poderia ter acrescentado uma. Desconfie de uma captura que você não reconhece |
| Uma captura foi alterada no disco e não é exibida | Os arquivos dela estão danificados, ou alguém mexeu neles. Um backup pode ainda tê-la |
| Uma captura foi removida fora do Lockshot | Os arquivos dela sumiram da pasta. Aparece uma vez só |
| Uma chave da galeria foi alterada no disco | As capturas que dependem dela não podem ser lidas. Restaure um backup |
| O algoritmo ou a chave pública foram alterados no disco | Grave. Quem fez isso pode conseguir ler as capturas tiradas desde então. Descubra o que aconteceu antes de voltar a usar a galeria e restaure um backup |
