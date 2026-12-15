# Preferências

Clique com o direito no ícone da câmera e escolha **Preferências**. Cada mudança é gravada na hora, e não é
preciso senha.

## Geral

| Opção | O que faz |
| --- | --- |
| **Idioma** | Português ou inglês, ou o idioma do Windows. A galeria muda na próxima vez que abrir |
| **Iniciar o Lockshot com o Windows** | Abre o Lockshot quando você entra no Windows. Se mover a pasta do programa, abra-o uma vez no lugar novo |
| **Rolar para baixo aumenta as anotações** | Desligue para inverter a roda do mouse |

## Captura

| Opção | O que faz |
| --- | --- |
| **Atalho de captura** | Clique no campo e aperte as novas teclas. **Usar Print Screen** volta ao padrão |
| **Guardar na galeria as capturas copiadas** | Desligado, Copiar só copia |
| **Guardar na galeria as capturas salvas em arquivo** | Desligado, Salvar só grava o arquivo |
| **Guardar a tela congelada inteira com cada captura** | Permite escolher outra região ao reeditar. Desligado, só a região é guardada, o que ocupa menos espaço |
| **Manter as cópias fora do histórico e da nuvem da área de transferência** | Desligado, as cópias podem aparecer no Win+V |
| **Nome do arquivo** | O nome sugerido ao salvar e ao exportar. Veja abaixo |

Mesmo com as duas opções de guardar capturas desligadas, **Salvar na Galeria** ainda guarda uma quando você
pede.

No nome do arquivo, `{date}` vira a data, `{time}` a hora e `{number}` o número da captura na galeria.
`Relatório {number} {date}` dá `Relatório 12 2026-12-14.png`.

## Galeria

| Opção | O que faz |
| --- | --- |
| **Atalho da galeria** | Abre a galeria de qualquer lugar. Fica desligado até você escolher um |
| **Bloquear a galeria após** | De 1 a 60 minutos sem uso |

Um atalho precisa de Ctrl, Alt ou Win, exceto com as teclas F1 a F24, Print Screen, Pause, Scroll Lock e
Insert.

## O arquivo de configuração

Tudo isso, e a lista das suas galerias, fica no `lockshot.toml`, ao lado do programa. Para levar o Lockshot
a outro computador, copie a pasta dele com esse arquivo dentro. Se uma galeria for parar em outro lugar,
acrescente-a com **Adicionar Galeria Existente…**.

O arquivo não tem senhas nem nada sobre as suas capturas, mas mostra onde estão as suas galerias. Você pode
apagá-lo, com o Lockshot fechado, para voltar ao padrão. Suas galerias não são tocadas, e você as
acrescenta de novo à lista.
