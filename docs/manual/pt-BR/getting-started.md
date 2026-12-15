# Primeiros passos

## Instalar

O Lockshot não tem instalador. Baixe o `.zip` na
[página de versões](https://github.com/ClaudeDuty/lockshot/releases) e extraia a pasta `Lockshot` num
lugar seu, como `C:\Ferramentas`. Não a coloque dentro de `Arquivos de Programas`, porque o Lockshot
grava as configurações ao lado dele mesmo. Estes são os programas:

| Arquivo | O que é |
| --- | --- |
| `lockshot.exe` | O programa que captura. Fica na área de notificação, perto do relógio |
| `lockshot-gallery.exe` | A galeria e as Preferências. O `lockshot.exe` abre para você |
| `lockshot-cli.exe` | Opcional: a [linha de comando](cli.md) |

Abra o `lockshot.exe`. Nenhuma janela aparece: surge um ícone de câmera na área de notificação. Se você
não o vir, procure na setinha que mostra os ícones ocultos.

Os executáveis não têm assinatura digital, então o Windows pode mostrar "O Windows protegeu o
computador" na primeira vez. Confira se os arquivos vieram da página do próprio projeto antes de
escolher **Mais informações** e **Executar assim mesmo**. Para conferir o download, compare o que este
comando mostra com o SHA-256 da página de versões:

```powershell
Get-FileHash .\lockshot-0.1.0-windows-x64.zip
```

Para o Lockshot abrir com o Windows, ligue a opção nas [Preferências](preferences.md), na página
**Geral**.

## A primeira captura

1. Aperte **Print Screen**. A tela congela e escurece.
2. Arraste com o botão esquerdo para escolher uma região.
3. Desenhe nela, se quiser, com a barra ao lado da região.
4. Aperte **Ctrl+C** para copiar, ou **Ctrl+S** para salvar como arquivo PNG.

Esc sai sem guardar nada. Se o Print Screen não fizer nada, veja
[Problemas comuns](troubleshooting.md#o-print-screen-não-captura).

## A primeira galeria

As capturas só são guardadas quando existe uma galeria. Para criar uma:

1. Dê um clique duplo no ícone da câmera, ou clique nele com o direito e escolha **Galeria**.
2. Dê um **Nome** à galeria e escolha um **Local**. A galeria ganha ali uma pasta só dela, e a janela
   mostra o caminho completo.
3. Digite uma **Senha** duas vezes.
4. Deixe o **Algoritmo de chave pública** como está, a menos que você tenha um motivo para trocar. O
   recomendado foi feito para resistir a computadores quânticos.
5. Escolha **Criar Galeria**.

> **Não há como recuperar uma senha perdida.** Sem ela, ninguém consegue ler a galeria, nem você.
> Guarde-a num gerenciador de senhas, ou [adicione uma segunda senha](gallery-settings.md#senhas) e
> guarde essa num lugar seguro.

Daí em diante, toda captura copiada ou salva também fica guardada na galeria. Capturar nunca pede a
senha: só olhar a galeria pede.

Já tem uma galeria, num pendrive, por exemplo? Escolha **Abrir uma Galeria Existente…** nessa mesma tela
e indique a pasta dela.

## O menu do ícone

Clique com o direito no ícone da câmera:

| Item | O que faz |
| --- | --- |
| **Capturar** | Captura na hora, como o atalho |
| **Galeria** | Abre a galeria, como o clique duplo |
| **Salvar Capturas em** | Escolhe qual galeria recebe as capturas novas |
| **Preferências** | Abre as [Preferências](preferences.md) |
| **Sair** | Fecha o Lockshot |

## Atualizar

1. Feche a galeria e escolha **Sair** no menu do ícone.
2. Extraia a versão nova por cima da pasta antiga, substituindo os arquivos. Suas configurações, no
   `lockshot.toml`, não estão no `.zip` e continuam como estão.
3. Abra o `lockshot.exe`.

Uma versão nova pode atualizar o formato de uma galeria ao abri-la, e depois disso as versões mais antigas
não a abrem mais. Faça um [backup](security.md#fazer-backup) antes.

## Remover o Lockshot

Desligue **Iniciar o Lockshot com o Windows** nas Preferências, escolha **Sair** no menu do ícone e
apague a pasta do programa. Suas galerias estão nas pastas que você escolheu e continuam lá: apague-as
também só se não quiser mais as capturas.
