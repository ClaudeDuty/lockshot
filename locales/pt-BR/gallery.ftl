gallery-window-title = Galeria do Lockshot
gallery-open-failed = O Lockshot não conseguiu abrir a janela da galeria.
gallery-key-changed = A captura não foi guardada: a chave da galeria foi alterada no disco desde o último desbloqueio, e quem a alterou poderia ler as novas capturas. Abra a galeria para ver o alerta.
gallery-changed-elsewhere = Outra cópia do Lockshot mudou as chaves desta galeria depois que ela foi aberta aqui, por exemplo trocando a chave mestra. Nada foi gravado. A galeria vai ser bloqueada agora, e você a abre de novo com a senha atual.
gallery-not-stored = A captura não pôde ser guardada na galeria.
gallery-none-to-store = A captura não foi guardada, porque ainda não há galeria. Abrir a galeria para criar uma?

## Primeira galeria

gallery-create-heading = Crie sua galeria
gallery-create-intro = As capturas copiadas e salvas ficam guardadas aqui, cifradas. Escolha um nome, um local e uma senha.
gallery-name-label = Nome
gallery-folder-label = Local
gallery-folder-choose = Escolher Pasta…
gallery-folder-none = Nenhum local escolhido ainda.
gallery-folder-dialog-title = Escolha onde criar a galeria
# $path: a pasta própria da galeria nova, dentro do local escolhido e com o nome dela.
gallery-destination = A galeria ganha uma pasta só dela: { $path }
gallery-password-label = Senha
gallery-password-again-label = Repita a senha
gallery-password-warning = Não há como recuperar uma senha perdida: sem ela, ninguém consegue ler a galeria, nem você.
gallery-create-button = Criar Galeria
gallery-creating = Criando a galeria…
gallery-error-passwords-differ = As duas senhas não são iguais.
gallery-error-name = O nome precisa ter de 1 a 100 caracteres.
gallery-error-folder-not-empty = Esta pasta já tem outros arquivos. Escolha uma pasta vazia ou nova.
gallery-error-folder-taken = A pasta { $path } já existe e tem outros arquivos. Escolha outro nome ou outro local.

## Desbloqueio

gallery-unlock-intro = Digite a senha para abrir a galeria.
gallery-unlock-button = Desbloquear
gallery-unlocking = Desbloqueando…
gallery-error-wrong-password = A senha não está correta.
gallery-error-open-failed = Não foi possível abrir a galeria.
# $minutes: o tempo de bloqueio escolhido nas Preferências.
gallery-auto-lock-note = { $minutes ->
    [one] A galeria se bloqueia sozinha após 1 minuto sem uso e quando o computador entra em suspensão.
   *[other] A galeria se bloqueia sozinha após { $minutes } minutos sem uso e quando o computador entra em suspensão.
}
gallery-unlock-unavailable = A unidade em que esta galeria está não está conectada. Conecte-a e tente novamente.
gallery-unlock-missing = A pasta desta galeria não foi encontrada. Ela pode ter sido movida ou apagada. Se estiver numa unidade desconectada, conecte-a e tente novamente. Senão, você pode criar a galeria novamente no mesmo lugar.
gallery-try-again = Tentar Novamente
gallery-recreate-button = Criar Novamente
gallery-recreate-heading = Criar a galeria novamente
gallery-recreate-intro = Uma galeria nova e vazia toma o lugar da que não foi encontrada. As capturas que estavam nela não podem ser recuperadas. Escolha o nome, a pasta e a senha.
gallery-missing-capture = A captura não foi guardada, porque a galeria “{ $name }” não foi encontrada. Abrir a galeria para conectá-la novamente ou criá-la outra vez?

## Navegação

gallery-subtitle = { $count ->
    [0] Nenhuma captura ainda
    [one] Uma captura
   *[other] { $count } capturas
}
# A hora em que a captura foi feita; $hour e $minute têm dois dígitos.
gallery-time = { $hour }:{ $minute }
gallery-empty = Nenhuma captura ainda. As capturas copiadas e salvas vão aparecer aqui.
# Título de um dia de capturas.
gallery-day = { $day } de { $month ->
    [1] janeiro
    [2] fevereiro
    [3] março
    [4] abril
    [5] maio
    [6] junho
    [7] julho
    [8] agosto
    [9] setembro
    [10] outubro
    [11] novembro
   *[12] dezembro
} de { $year }
gallery-problems-heading = Capturas que não podem ser exibidas
gallery-badge-new = Nova
gallery-badge-tampered = Alterada no disco
gallery-badge-unreadable = Ilegível
gallery-back = Voltar
gallery-zoom-hint = Clique na imagem para vê-la no tamanho real e arraste-a com o botão direito.
gallery-copy = Copiar
gallery-export = Exportar PNG…
gallery-delete = Excluir…
gallery-copied = A captura foi copiada.
gallery-exported = A captura foi exportada.
gallery-error-action = O Lockshot não conseguiu fazer isso com a captura.
gallery-error-tampered = Esta captura foi alterada no disco depois de salva, por isso não é exibida.


## Janela principal (fase 5, Slint)

gallery-window-title-named = { $name } – Galeria do Lockshot
# A hora em que a captura foi feita; $hour, $minute e $second têm dois dígitos.
gallery-time-seconds = { $hour }:{ $minute }:{ $second }
# O tamanho de uma captura em pixels.
gallery-size = { $width } × { $height }
# O título de uma miniatura; as capturas são numeradas a partir da mais antiga, que é a 1.
gallery-capture-title = Captura { $number }
# Abaixo do título de uma miniatura: $time como gallery-time-seconds o escreve, $size como gallery-size.
gallery-capture-details = { $time } · { $size }
gallery-day-count = { $count ->
    [one] uma captura
   *[other] { $count } capturas
}
gallery-toolbar-export = Exportar…
gallery-open = Abrir
gallery-reedit = Reeditar
gallery-theme = Tema
gallery-properties = Propriedades
gallery-shortcut-open = Enter
gallery-shortcut-copy = Ctrl+C
gallery-shortcut-export = Ctrl+S
gallery-shortcut-reedit = Ctrl+E
gallery-shortcut-properties = Alt+Enter
gallery-shortcut-delete = Del
gallery-status-selected = { $count ->
    [0] Nenhuma selecionada
    [one] Uma selecionada
   *[other] { $count } selecionadas
}
# Quando a captura foi feita; todos os números menos $year têm dois dígitos.
gallery-status-created = Criada { $day }/{ $month }/{ $year } { $hour }:{ $minute }:{ $second }
# $unlocked e $locks são horas do dia, como gallery-time-seconds as escreve.
gallery-status-unlocked = Desbloqueada { $unlocked } · bloqueia { $locks }
gallery-status-thumbnails = Miniaturas
gallery-status-percent = { $percent }%


## Ações (fase 5, Slint)

gallery-delete-title-count = { $count ->
    [one] Excluir esta captura?
   *[other] Excluir estas { $count } capturas?
}
gallery-delete-text-count = { $count ->
    [one] Ela é excluída para sempre e não pode ser recuperada. Backups e cópias antigas da pasta da galeria não são afetados.
   *[other] Elas são excluídas para sempre e não podem ser recuperadas. Backups e cópias antigas da pasta da galeria não são afetados.
}
gallery-exported-count = { $count ->
    [one] A captura foi exportada.
   *[other] { $count } capturas foram exportadas.
}
gallery-deleted-count = { $count ->
    [one] A captura foi excluída.
   *[other] { $count } capturas foram excluídas.
}
gallery-export-folder-title = Escolha uma pasta para as capturas exportadas
gallery-close = Fechar
gallery-theme-system = Seguir o Windows
gallery-theme-light = Claro
gallery-theme-dark = Escuro
gallery-property-created = Criada
gallery-property-changed = Alterada
gallery-property-versions = Versões
gallery-property-size = Tamanho
gallery-property-screen = Tela guardada
gallery-property-monitors = Monitores
gallery-property-annotations = Anotações
# Todos os números menos $year têm dois dígitos.
gallery-property-date-time = { $day }/{ $month }/{ $year } { $hour }:{ $minute }:{ $second }
gallery-property-never = Nunca
gallery-property-pixels = { $width } × { $height } pixels
gallery-property-screen-selection = Só a região selecionada
gallery-property-monitors-value = { $count ->
    [one] Um monitor
   *[other] { $count } monitores
}
gallery-property-annotations-value = { $count ->
    [0] Nenhuma
    [one] Uma anotação
   *[other] { $count } anotações
}
gallery-property-unknown = Não foi possível ler


## Visualizador (fase 5, Slint)

gallery-viewer-title = { $capture } – { $gallery }
gallery-previous = Anterior
gallery-next = Próxima
gallery-fit = Ajustar
# O botão de zoom que mostra a captura no tamanho real.
gallery-actual-size = 100%
# A posição da captura do visualizador entre as da galeria.
gallery-viewer-position = { $position } de { $total }
gallery-viewer-annotations = { $count ->
    [0] Nenhuma anotação
    [one] 1 anotação
   *[other] { $count } anotações
}
gallery-viewer-hint = Roda: zoom · botão esquerdo: arrastar · ← →: navegar

## O que o desbloqueio encontrou

gallery-notice-new = { $count ->
    [one] Uma captura foi salva enquanto a galeria estava bloqueada. Qualquer pessoa que possa gravar na pasta dela poderia tê-la acrescentado.
   *[other] { $count } capturas foram salvas enquanto a galeria estava bloqueada. Qualquer pessoa que possa gravar na pasta dela poderia tê-las acrescentado.
}
gallery-notice-arrived = { $count ->
    [one] Uma captura foi acrescentada com a galeria aberta. Qualquer pessoa que possa gravar na pasta dela poderia tê-la acrescentado.
   *[other] { $count } capturas foram acrescentadas com a galeria aberta. Qualquer pessoa que possa gravar na pasta dela poderia tê-las acrescentado.
}
gallery-notice-tampered = { $count ->
    [one] Uma captura foi alterada no disco depois de salva e não é exibida.
   *[other] { $count } capturas foram alteradas no disco depois de salvas e não são exibidas.
}
gallery-notice-missing = { $count ->
    [one] Uma captura foi removida da galeria fora do Lockshot.
   *[other] { $count } capturas foram removidas da galeria fora do Lockshot.
}
gallery-notice-untrusted = { $count ->
    [one] Uma chave da galeria foi alterada no disco, então as capturas cifradas para ela não podem ser lidas.
   *[other] { $count } chaves da galeria foram alteradas no disco, então as capturas cifradas para elas não podem ser lidas.
}
gallery-notice-header = Atenção: o algoritmo ou a chave pública da galeria foram alterados no disco. As capturas feitas desde então podem ter ficado legíveis para quem fez a alteração.

## Exclusão

gallery-delete-title = Excluir esta captura?
gallery-delete-text = Ela é apagada de vez e não pode ser recuperada. Backups e cópias antigas da pasta da galeria não são alcançados por isto.
gallery-delete-confirm = Excluir
gallery-cancel = Cancelar

# Reeditar uma captura.
gallery-reedit-failed = O Lockshot não conseguiu abrir a captura para reeditar.
gallery-reedit-damaged = As anotações desta captura não podem ser lidas, então ela não é aberta para reeditar.
gallery-property-versions-value = { $count ->
    [0] Nenhuma
    [one] Uma versão anterior
   *[other] { $count } versões anteriores
}
gallery-versions = Versões…
gallery-versions-title = Versões da captura { $number }
gallery-versions-none = Esta captura não tem versões anteriores. Salvar uma reedição por cima guarda aqui a cena substituída.
gallery-version-title = Versão { $number }
# $time como gallery-property-date-time escreve, $size como gallery-size.
gallery-version-taken = Tirada { $time } · { $size }
gallery-version-saved = Salva { $time } · { $size }
gallery-restore = Restaurar
gallery-version-restored = A versão { $number } voltou. A cena que ela substituiu foi guardada como versão.

## Várias galerias

gallery-galleries = Galerias
gallery-galleries-other = Outras Galerias
gallery-galleries-new = Nova Galeria…
gallery-galleries-add = Adicionar Galeria Existente…
gallery-galleries-remove = Remover da Lista…
gallery-settings = Configurações
gallery-open-existing = Abrir uma Galeria Existente…
gallery-add-dialog-title = Escolha a pasta de uma galeria
gallery-add-not-gallery = Esta pasta não tem uma galeria do Lockshot. Escolha a pasta em que a galeria foi criada.
gallery-remove-question = Remover “{ $name }” da lista? Os arquivos dela continuam em { $path }, e Adicionar Galeria Existente a traz de volta.

## Reeditar uma captura de uma tela maior

gallery-larger-title = Esta captura vem de uma tela maior
gallery-larger-text = Ela foi feita numa tela de { $width } × { $height } pixels, maior que este monitor ({ $monitor-width } × { $monitor-height }). Em tamanho real, ela abre em volta da seleção, com as bordas da tela fora da vista. Recortada, abre a parte em volta da seleção que cabe no monitor, e salvá-la cria uma captura nova.
gallery-larger-real = Abrir em Tamanho Real
gallery-larger-crop = Abrir Recortada
