# Problemas comuns

## O Print Screen não captura

O Lockshot avisa ao abrir quando não consegue usar a tecla. Os motivos mais comuns:

- **O Windows abre a Ferramenta de Captura no lugar.** Nas **Configurações → Acessibilidade → Teclado** do
  Windows, desligue **Usar a tecla Print Screen para abrir a captura de tela** e reinicie o Lockshot.
- **Outro programa pegou a tecla**, como outra ferramenta de captura. Feche-o ou desligue o atalho dele, e
  reinicie o Lockshot.
- **O Lockshot não está aberto.** Procure o ícone da câmera perto do relógio, também na setinha que mostra os
  ícones ocultos.

Você também pode escolher outro atalho nas [Preferências](preferences.md). Enquanto isso, use **Capturar** no
menu do ícone.

## As capturas não aparecem na galeria

- Ainda não há galeria. Nesse caso, Copiar e Salvar funcionam sem guardar nada. Dê um clique duplo no ícone
  da câmera para criar uma.
- Elas estão indo para outra galeria. Veja **Salvar Capturas em** no menu do ícone.
- Guardar as capturas copiadas ou salvas foi desligado nas [Preferências](preferences.md), na página
  **Captura**.
- Você saiu com Esc ou Fechar, que não guardam nada.

## "A captura não foi guardada: a chave da galeria foi alterada no disco"

A chave pública da galeria não é a que o Lockshot viu na última vez que você a abriu. Abra a galeria. Se ela
mostrar um aviso sobre o algoritmo ou a chave pública, leia [Avisos](gallery.md#avisos). Se abrir sem esse
aviso, por exemplo porque você pôs de volta um backup feito antes de uma troca de chaves, as capturas novas
voltam a ser guardadas.

## A pasta da galeria não foi encontrada

A unidade está desconectada, ou a pasta foi movida, renomeada ou apagada.

- Conecte a unidade e escolha **Tentar Novamente**.
- Se você moveu a pasta, escolha **Outras Galerias**, depois **Adicionar Galeria Existente…**, e indique o
  lugar novo.
- **Criar Novamente** faz uma galeria nova e **vazia**. Não traz as capturas de volta.

## Esqueci a senha

Não há como recuperá-la. Se a galeria tiver outras senhas, qualquer uma a abre. Senão, ninguém consegue ler
as capturas. Você pode criar outra galeria e continuar capturando.

## A galeria demora cerca de um segundo para abrir

É de propósito: é o que torna lento adivinhar a senha.

## "Não foi possível abrir a galeria"

- Um Lockshot mais antigo não abre uma galeria já aberta por um mais novo. Use a versão mais nova.
- Os arquivos podem estar danificados. Restaure a pasta de um [backup](security.md#fazer-backup).

## Não dá para trocar as chaves ou a chave mestra

Se as configurações disserem que a galeria tem alertas, ou que uma captura não pode ser lida, veja as capturas
que a galeria marca. Exclua as danificadas, ou restaure um backup, e tente de novo. Nada é alterado enquanto
o problema continuar.

## As preferências voltaram ao padrão

O `lockshot.toml` não pôde ser lido, ou o Lockshot não consegue gravar na própria pasta. Tire-o de `Arquivos de
Programas` e ponha-o numa pasta sua.

## Relatar um problema

Abra uma issue na página do projeto no GitHub, com a sua versão do Windows, quantos monitores você usa e os
passos que levam ao problema. **Não anexe uma galeria, uma senha nem uma captura com dados pessoais.**
