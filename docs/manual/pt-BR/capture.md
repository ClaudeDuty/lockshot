# Capturar e anotar

Aperte **Print Screen**, ou escolha **Capturar** no menu do ícone. Todos os monitores congelam de uma
vez, e a captura é recortada dessa imagem congelada, então nada se mexe enquanto você trabalha.

## A região

| Para | Faça isto |
| --- | --- |
| Escolher uma região | Arraste com o botão esquerdo. Com Shift, sai quadrada |
| Mover | Arraste de dentro dela, ou use as setas, um pixel por vez |
| Redimensionar | Arraste uma das oito alças. Shift num canto mantém a proporção |
| Redimensionar um pixel | Shift com as setas move a borda direita e a de baixo |
| Começar de novo | Arraste de fora dela |

Um rótulo mostra o tamanho em pixels. Arrastar a região contra a borda da tela a encolhe, e voltar antes
de soltar devolve o tamanho.

As ações do mouse valem com o cursor de região, o primeiro botão da barra vertical. Com uma ferramenta de
desenho escolhida, arrastar desenha.

## As ferramentas

A barra vertical aparece ao lado da região. De cima para baixo:

| Ferramenta | O que faz |
| --- | --- |
| Cursor de região | Escolhe, move e redimensiona a região |
| Mover | Seleciona anotações já desenhadas |
| Lápis | Desenha à mão livre. Um clique faz um ponto |
| Linha, Seta | Arraste de uma ponta à outra |
| Retângulo, Elipse | Arraste de um canto ao outro. Shift faz um quadrado ou um círculo |
| Marcador | Um traço largo e translúcido |
| Texto | Veja [Texto e censura](text-and-redaction.md#texto) |
| Censura | Veja [Texto e censura](text-and-redaction.md#censura) |
| Cor | Escolhe a cor |
| Desfazer | Desfaz a última mudança |

A ferramenta continua ativa depois de desenhar, pronta para a próxima anotação. Clique nela de novo para
voltar ao cursor de região.

**Tamanho.** A roda do mouse muda o tamanho da próxima anotação, da que você está desenhando ou da
selecionada. Rolar para baixo aumenta. As [Preferências](preferences.md) podem inverter isso.

**Formas preenchidas.** Clique com o direito no botão do Retângulo ou da Elipse e escolha **Contorno** ou
**Preenchido** para as próximas. A escolha vale até a captura fechar.

## Mudar o que você desenhou

As anotações continuam editáveis até você copiar ou salvar. Escolha **Mover** e então:

| Para | Faça isto |
| --- | --- |
| Selecionar | Clique na anotação |
| Mover | Arraste |
| Ajustar a forma | Arraste uma das alças. Shift mantém a proporção de retângulos e elipses |
| Trocar a cor | Escolha uma cor com ela selecionada |
| Mudar o tamanho | Gire a roda do mouse |
| Trocar entre contorno e preenchido | Clique com o direito num retângulo ou numa elipse |
| Editar um texto | Dê um clique duplo nele |
| Apagar | Aperte Delete |

Ctrl+Z desfaz e Ctrl+Y, ou Ctrl+Shift+Z, refaz. As anotações podem passar da borda da região: só a parte
de dentro aparece no resultado.

## Cores

Clique no botão de cor para ver cores prontas e um seletor simples. Clique com o direito para mais:

- **Cores Avançadas…** abre um círculo de cores com opacidade e com abas RGB, HSV, HSL, CMYK e Hex, em
  que você pode digitar valores exatos.
- **Restaurar a Cor** volta ao vermelho inicial.
- **Pegar da Tela** transforma o cursor numa lupa que pega uma cor da tela congelada e mostra o código
  dela. Clique, Enter ou Espaço pegam a cor, as setas movem um pixel, e Esc ou o clique direito cancelam.

## Guardar o resultado

A barra horizontal, abaixo da região, tem estes botões:

| Botão | Atalho | O que faz |
| --- | --- | --- |
| **Salvar na Galeria** | | Guarda a captura na galeria, sem copiar nem salvar um arquivo |
| **Copiar** | Ctrl+C | Copia a imagem e a guarda na galeria |
| **Salvar** | Ctrl+S | Salva um arquivo PNG onde você escolher e guarda a captura na galeria |
| **Fechar** | Esc | Sai sem guardar nada |

Nas [Preferências](preferences.md), dá para Copiar e Salvar não guardarem mais a captura na galeria.

A imagem copiada fica fora do histórico da área de transferência do Windows (Win+V) e da que é
sincronizada entre computadores, a menos que você desligue isso nas Preferências.

> Um PNG salvo é um arquivo comum, **sem cifra**. Quem puder abrir a pasta pode vê-lo.
