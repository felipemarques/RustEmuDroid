# RustEmuDroid

[English](README.md) · [Español](README.es-ES.md) · [Downloads para Windows e Linux](https://github.com/felipemarques/RustEmuDroid/releases/latest) · [Histórico de desempenho](docs/performance-history.pt-BR.md)

O RustEmuDroid executa jogos e aplicativos Android em uma única janela no Windows e no Linux x86-64. O cliente em Rust inicia a máquina virtual, exibe a tela do Android e controla a entrada e a janela. Dentro da VM, a Home abre diretamente na biblioteca de jogos instalados. O painel e a Home são livres de anúncios. O idioma padrão é português brasileiro. Em **Configurações → Sistema → Idioma**, escolha inglês dos Estados Unidos ou espanhol da Espanha e salve para mudar o painel e a Home do Android juntos. Cada jogo ou aplicativo instalado controla o próprio idioma.

![Janela do RustEmuDroid com a biblioteca de jogos do Android](docs/screenshots/pt-br/games.png)

A partir da v1.2.0, a Home do Android tem três abas na barra à esquerda. **Jogos** abre com **Continuar jogando**: o último jogo aberto pela Home e o botão **JOGAR**, acima dos seus jogos na ordem dos que você mais abre pela Home, cada um com quando foi jogado pela última vez. **Aplicativos** mostra o resto em ícones. **Tema** escolhe a cor de destaque (laranja, magenta, ciano, violeta, âmbar ou verde) e cantos angulares ou arredondados. A mesma escolha fica em **Configurações → Exibição → Cor e cantos** no computador, e mudar em um lugar muda nos dois. A busca filtra a aba aberta. A Home conta só os jogos abertos por ela e não lê nada de outros apps.

A janela do computador ganha o mesmo visual na v1.2.0. A tela da sessão, as Configurações, a Ajuda, os outros diálogos e o gerenciador RustEmuDroid Multi ficam sobre uma página quase preta iluminada de leve na cor de destaque, com painéis translúcidos e bordas finas de luz. Botões, campos, cartões, menus, etiquetas e diálogos seguem o formato dos cantos, cortados em dois cantos ou arredondados. **INICIAR ANDROID**, **Salvar** e os botões de iniciar do gerenciador brilham, e uma marca fina e luminosa mostra a página aberta nas Configurações e o Android escolhido no gerenciador. Mudar a cor ou os cantos muda a janela na hora: as Configurações mostram a escolha enquanto estão abertas, e **Cancelar** volta para a salva. O caranguejo mascote também veste a cor escolhida: na barra de título, na tela inicial, nas Configurações e na Ajuda, no gerenciador, na janela remota, na Home do Android e nos ícones da janela e da bandeja onde o sistema permite; o ícone do arquivo do programa e dos atalhos continua o caranguejo vermelho-alaranjado original. Nada é iluminado atrás da imagem do Android enquanto ele roda, então os jogos são desenhados como antes. [Notas da v1.2.0, em inglês](docs/releases/v1.2.0.md)

*Os jogos da captura foram instalados no perfil de teste. Um perfil novo começa com os aplicativos fornecidos pela imagem Android.*

## Executar uma versão compilada

1. Abra a [versão mais recente no GitHub](https://github.com/felipemarques/RustEmuDroid/releases/latest) e localize **Assets**.
2. No Windows, extraia `RustEmuDroid-vX.Y.Z-windows-x86_64.zip` em uma pasta com permissão de escrita. No Linux, extraia `RustEmuDroid-vX.Y.Z-linux-x86_64.tar.gz` com `tar -xzf` para preservar a permissão de execução. O nome do arquivo traz a versão no lugar de `X.Y.Z`. Na versão atual, a v1.10.0, os arquivos são `RustEmuDroid-v1.10.0-windows-x86_64.zip` e `RustEmuDroid-v1.10.0-linux-x86_64.tar.gz`. A versão também traz o app do celular para [jogar à distância](#jogar-à-distância), `RustEmuDroid-Remote-…apk`.
3. No Windows, abra `rustemudroid.exe`. No Linux, execute `./rustemudroid` na pasta extraída. Em um PC sem runtime, selecione **Instalar runtime ou imagem Android**.

| Ação | Windows PowerShell | Terminal Linux |
|---|---|---|
| Verificar o motor e a virtualização | `.\rustemudroid.exe doctor` | `./rustemudroid doctor` |
| Abrir o painel | `.\rustemudroid.exe ui` | `./rustemudroid ui` |

Para baixar uma compilação de desenvolvimento, entre no GitHub, abra uma [execução bem-sucedida de Desktop builds](https://github.com/felipemarques/RustEmuDroid/actions/workflows/build.yml) e baixe o pacote em **Artifacts**.

O pacote contém apenas o executável, `rustemudroid.exe` no Windows ou `rustemudroid` no Linux. O executável inclui o APK da Home do RustEmuDroid. O executável para Linux também traz a pequena biblioteca que protege a memória de vídeo com algumas placas de vídeo (v0.24.1). O motor e a imagem Android são fornecidos separadamente. Os motores experimentais para Windows, o de cache Vulkan e o de desempenho, são compilados à parte e não fazem parte do download. Compilar o projeto também exige Rust e Cargo.

## Atualizações

Na primeira vez que abre, o RustEmuDroid pergunta se deve procurar versões novas. Nada se abre sozinho por cima do Android: enquanto o Android inicia ou roda na janela, a pergunta (e as novidades depois de uma atualização) espera atrás do botão **Atualizações?** (ou **Novidades**) na barra de título. Se você disser sim, ele pede ao GitHub o número da versão mais recente ao abrir e a cada 12 horas, e nada mais (veja [Privacidade das atualizações](#privacidade-das-atualizações)). **Configurações → Sistema → Atualizações** liga ou desliga isso, e **Procurar agora** pergunta na hora. Quando sai uma versão nova:

- o ícone do gerenciador na bandeja ganha um sinal verde com uma seta, a dica dele diz "RustEmuDroid X.Y.Z foi lançado" e o menu começa com **Atualizar para o RustEmuDroid X.Y.Z…**. Uma notificação avisa uma vez por versão: a notificação do próprio ícone no Windows, uma notificação da área de trabalho no Linux quando o `notify-send` está instalado;
- a janela do Android mostra o botão **Nova versão X.Y.Z** na barra de título, e o RustEmuDroid Multi uma linha abaixo da barra de título, até **Depois**.

**Atualizar agora** baixa da versão o pacote do seu sistema, com o `SHA256SUMS` e a assinatura dele, `SHA256SUMS.sig`. O RustEmuDroid confere se a assinatura é a da chave de versões embutida nele (Ed25519; a metade pública é [build-aux/release-key.pub](build-aux/release-key.pub)), se as somas assinadas listam o pacote da versão que ele instala, mais nova que a que está rodando, e se o pacote bate com a linha dele. Só então põe o executável novo no lugar do que está rodando; o antigo fica ao lado como `rustemudroid.previous.exe` no Windows ou `rustemudroid.previous` no Linux. A pasta de dados (`.rustemudroid/`), o runtime e as imagens Android não são tocados. Com Androids abertos ele pergunta antes: **Atualizar quando fecharem** ou **Parar todos e atualizar**. **Reiniciar agora** abre a versão nova, que mostra uma vez o que há de novo nela. Qualquer coisa que não confira é recusada e o RustEmuDroid fica como estava, com **Baixar** para abrir a página da versão. Uma versão sem assinatura, ou uma compilação sem a chave de versões, oferece só **Baixar** ([Somas assinadas](docs/releases.md#signed-checksums)). As versões são assinadas a partir da v1.8.0. Versões anteriores à v1.8.0 não se atualizam sozinhas: baixe a v1.8.0 à mão uma vez.

Um RustEmuDroid compilado de uma cópia Git, como o [Abrir RustEmuDroid.cmd](Abrir%20RustEmuDroid.cmd) compila, não é substituído por uma versão publicada. O **Atualizar agora** dele roda `git pull --ff-only` e o mesmo `cargo build --locked --release --features ui` na mesma pasta de saída, só quando a cópia não tem mudanças sem commit, e depois oferece **Reiniciar agora**.

No terminal, `rustemudroid update` diz se há uma versão mais nova, e `rustemudroid update --install` a instala com as mesmas conferências.

### Privacidade das atualizações

A consulta é um pedido a `https://github.com/felipemarques/RustEmuDroid/releases/latest`, feito só com **Procurar versões novas** ligado ou quando você pede (**Procurar agora**, `rustemudroid update`). O RustEmuDroid lê a versão do endereço para onde o GitHub redireciona; ele se identifica como `RustEmuDroid/<versão>` e não envia identificador, configuração nem dados de uso. O GitHub vê o pedido como vê qualquer visita, com o seu endereço IP. Instalar baixa os arquivos da versão do GitHub. O que as janelas sabem das atualizações fica em `updates.json`, na pasta de dados.

## Preparar o ambiente Android

| Requisito | Windows x86-64 | Linux x86-64 |
|---|---|---|
| Virtualização | Habilite a virtualização do processador no firmware e **Plataforma do Hipervisor do Windows** nos Recursos do Windows. | Habilite a virtualização e permita que seu usuário leia e escreva em `/dev/kvm`. Confira com `test -r /dev/kvm && test -w /dev/kvm`. |
| Vídeo e desktop | Instale o driver da placa de vídeo para usar aceleração da GPU. | Use uma sessão gráfica X11 ou Wayland com OpenGL. O som do Android precisa de algumas bibliotecas do sistema usadas pela janela do motor; o RustEmuDroid diz quais faltam. O seletor de APK depende do portal de arquivos do desktop. Se os jogos fecharem ou congelarem o Android, escolha **GPU do computador**: com as placas de vídeo que precisam disso, o RustEmuDroid prepara sozinho a memória de vídeo do emulador. [Placas de vídeo no Linux, em inglês](docs/linux-runtime.md#amd-graphics-on-bare-metal-linux) |
| Ambiente Android | Use o assistente de instalação, um emulador compatível já instalado ou um SDK compatível. | Use o assistente de instalação ou um runtime x86-64 compatível. |

### Primeira instalação pelo RustEmuDroid

1. Escolha **Original** para Android 15 AOSP ou **Google Play** para Android 17 com Play Store. A opcional **Android 11 (apps de 32 bits)** serve para apps que só têm código de 32 bits ([veja abaixo](#apps-só-de-32-bits)). Clique em **Consultar download** para ver a pasta, o tamanho máximo e os termos do Google.
2. Se concordar com os termos, marque a caixa e clique em **Baixar e instalar**. O RustEmuDroid baixa o emulador, o ADB e a imagem diretamente do Google e confere o tamanho e o checksum de cada arquivo. Reserve espaço também para descompactá-los.
3. Clique em **Usar e iniciar este perfil**. Para adicionar a outra imagem depois, abra o mesmo assistente em **Configurações → Sistema**. O instalador reutiliza os componentes gerenciados já presentes. Cada perfil tem seus próprios dados de aplicativos.

![Assistente de instalação em português com o tamanho e os termos do download](docs/screenshots/pt-br/setup.png)

O assistente funciona sem uma instalação prévia do Android SDK, Android Studio, Java ou `sdkmanager`. No Windows, os componentes ficam em `%LOCALAPPDATA%\RustEmuDroid\runtime`. No Linux, ficam em `$XDG_DATA_HOME/RustEmuDroid/runtime` ou, por padrão, `~/.local/share/RustEmuDroid/runtime`.

No terminal, execute `runtime-setup --image original`, `runtime-setup --image google-play` ou `runtime-setup --image android11` como argumento do executável para consultar os termos e o tamanho. Para iniciar o download após a leitura, repita o comando com `--accept-license`. Para reaproveitar um aceite anterior idêntico, use `--licenses-from <pasta-de-licenças>`. Para instalar em outra pasta, acrescente `--destination <pasta>` ao comando de instalação e abra o programa com `--sdk <pasta> ui`. O RustEmuDroid reconhece o emulador e o ADB instalados nessa pasta.

**Windows com um emulador compatível já instalado.** O RustEmuDroid só usa esse emulador quando você o escolhe: defina `RUSTEMUDROID_KEMU_ROOT` com a pasta dele, informe a pasta com `--sdk` ou crie o perfil a partir da imagem dele com `init --system-dir`. Ele nunca é escolhido sozinho, nem na pasta padrão; quando nenhum runtime é encontrado, o erro mostra a instalação vista. Esse modo usa o ADB, a imagem e o motor fornecidos por esse emulador, com GPU do computador ou Automática, e a saída do painel mostra esse motor a cada início.

**Runtime portátil no Windows ou Linux.** Dentro da pasta do executável, crie `runtime/`. Coloque nela os pacotes completos `emulator/` e `platform-tools/` do seu sistema e a árvore `system-images/` com a imagem Android. Execute `ui` a partir da pasta extraída. O launcher reconhece essa estrutura mesmo sem Android Studio ou variáveis do SDK. Preserve as bibliotecas e todos os arquivos da imagem. A opção `--sdk` continua disponível para selecionar outra instalação.

**Instalação pelo SDK.**

Com `sdkmanager` disponível no PATH, este comando instala as ferramentas e a imagem opcional do Google Play. Aceite as licenças do SDK quando forem apresentadas.

```sh
sdkmanager --install "emulator" "platform-tools" "system-images;android-37.0;google_apis_playstore;x86_64"
```

Outra imagem compatível é `system-images;android-35;google_apis;x86_64`. Consulte os pacotes com `sdkmanager --list`. Para localizar uma instalação do SDK, o cliente também aceita `ANDROID_HOME`, `ANDROID_SDK_ROOT` e a pasta padrão do sistema. [SDK Manager](https://developer.android.com/tools/sdkmanager) · [Aceleração do Android Emulator](https://developer.android.com/studio/run/emulator-acceleration)

No Ubuntu 24.04 com WSL2, a versão v0.7.0 para Linux iniciou o Android 17 com Google Play usando KVM. No WSLg, um jogo de ação em arena apresentou 60 quadros/s em uma partida com OpenGL ES nativo na GPU integrada do computador via Direct3D 12. O Vulkan do Android usou a CPU nesse computador. [Configuração, seleção do driver e medições, em inglês](docs/linux-runtime.md)

## Experimentar sem conta

Para ver o que o RustEmuDroid faz, não é preciso ter um jogo, um APK nem entrar na loja. **Experimentar sem conta**, na tela inicial, ou o botão de presente na barra da direita, abaixo de **Instalar APK**, abre uma lista curta de jogos e apps livres, de código aberto. Um clique em **Instalar e abrir** baixa o item, confere, instala e abre; se o Android estiver desligado, ele liga antes. Cada item mostra o ícone, o que testa, o tamanho e a licença:

| Item | O que testa | Tamanho |
|---|---|---|
| Mundo de blocos em 3D | 3D em OpenGL ES, esquema de teclado e mouse com visão livre | 44 MB |
| Corrida de kart em 3D | 3D em OpenGL ES, um controle ou as setas do teclado | 165 MB |
| Combate espacial em arena | app só com código ARM, pela tradução ARM da imagem, em 2D e 3D | 47 MB |
| Plataforma em Vulkan | 3D em Vulkan e tradução ARM juntos | 87 MB |
| Arcade espacial em Vulkan | Vulkan em x86-64, direcional na tela para um esquema de controle ou teclado | 74 MB |
| Masmorra em 2D, por turnos | jogar à distância pelo celular, gravação e capturas | 31 MB |

Os arquivos vêm de um repositório público de apps Android de código aberto, direto para este computador, sem conta; nada sobre você é enviado além do pedido do arquivo. O RustEmuDroid guarda o endereço, o tamanho e a impressão digital SHA-256 de cada arquivo e só instala um arquivo que bata com eles; qualquer outro é descartado. Os jogos são dos seus autores, com licenças livres. Abaixo da lista, a janela sugere o que testar em seguida: o editor de esquemas de controle, uma captura de tela, uma gravação, jogar à distância, uma segunda instância e **Fechar todos os aplicativos**.

![A janela Experimentar o RustEmuDroid sobre a tela inicial do Android, com jogos livres, o que cada um testa, o tamanho e a licença](docs/screenshots/pt-br/try-it.png)

Os ícones vêm do mesmo repositório, com as mesmas conferências, só depois que a janela abre; ficam em `try-it-pictures`, ao lado do `launcher.json`.

**Conferido** em 03/12/2026 no PC de testes com Windows (placa de vídeo dedicada, Android 17 com Google Play em 1600 × 900, perfil novo): cada um dos seis itens foi instalado e aberto pela janela, entre 1½ e 2 minutos do clique até o jogo na frente, quase tudo download. Jogando, o contador de quadros do Android mostrou 57 quadros/s no mundo de blocos, 60 na corrida de kart (menu e pista), 55 a 60 no modo 3D da arena e 60 na plataforma em Vulkan, no arcade em Vulkan e na masmorra. Jogar à distância com esses itens não foi testado.

## Escolher um perfil

Abra a engrenagem na barra de título. Cada perfil tem seu próprio disco gravável, aplicativos, contas e progresso salvo. **Original** é o perfil padrão daquele diretório de trabalho. A versão do Android depende da imagem escolhida.

| Configuração | Motor e primeiro uso |
|---|---|
| Original com um emulador compatível | No Windows, o RustEmuDroid pode usar a imagem Android 16 / API 36 e o motor correspondente de um emulador compatível já instalado nos modos GPU do computador e Automática, depois que você o escolhe com `RUSTEMUDROID_KEMU_ROOT`, `--sdk` ou `init --system-dir`. A configuração testada usa ANGLE/Vulkan. |
| Original com SDK ou runtime portátil | No primeiro uso, a busca verifica Google Play API 37.0, Google APIs 36, Google APIs 35 e depois a imagem AOSP `default` x86-64 mais recente disponível. Use `init --image` para selecionar um pacote específico. |
| Android 17 com Google Play | Instale a imagem Google Play API 37.0, selecione **Android 17** em **Configurações → Sistema → Perfil do Android** e salve. A imagem do SDK fornece a Play Store e o Google Play Services. O cartão indica quando a imagem está ausente. |
| Android 11 (apps de 32 bits), opcional | Instale pelo assistente de instalação (v0.36.0), selecione **Android 11** em **Configurações → Sistema → Perfil do Android** e salve. A imagem Google Play API 30 também roda apps que só têm código de 32 bits. Veja [abaixo](#apps-só-de-32-bits). |

A configuração de jogos solicita quatro vCPUs, 8 GiB de RAM para o Android e 1600 × 900 a 60 Hz. O perfil genérico do SDK solicita quatro vCPUs, 3 GiB e 1080 × 1920. No Windows, o motor de um emulador compatível já instalado usa um disco gravável separado na pasta `gaming/`.

### Apps só de 32 bits

A imagem Android 17 roda apenas apps de 64 bits. O Android recusa um app cujo código nativo é só de 32 bits (`armeabi-v7a`, `armeabi` ou `x86`). A partir da v0.36.0 o cliente oferece, para esses apps, um perfil opcional **Android 11 (apps de 32 bits)**. Ele usa a imagem oficial Google Play API 30, que roda código x86 de 32 bits direto e código ARM pela tradução da própria imagem. Escolha-o no assistente de instalação ou responda à janela que aparece quando uma instalação dessas falha. Com a imagem instalada, a janela reinicia o Android nesse perfil e instala o app nele. Sem ela, a janela fecha o Android e abre o instalador nessa imagem. Nada muda até você responder, e os outros perfis mantêm os dados.

Em troca: é um Android mais antigo, sem atualizações de segurança desde 2024, e alguns jogos novos não instalam nele. As correções do emulador para jogos são feitas para o Android 17; por isso, neste perfil, os drivers gráficos corrigidos, o modelo do aparelho, o driver OpenGL ES por jogo e as taxas acima de 60 Hz para jogos ficam desligados. Os detalhes do início e as Configurações dizem isso. Os termos da imagem, mostrados antes do download, limitam a tradução de apps ARM ao desenvolvimento e teste de apps. No PC de testes, a imagem (1,74 GiB com o emulador e o ADB) foi instalada pelo caminho do assistente. O Android 11 iniciou em 40,8 s no primeiro boot e em 26,3 s depois. Um app de teste só ARMv7 e outro só x86 instalaram e rodaram a 60 FPS na placa de vídeo do computador. [Notas da versão, em inglês](docs/releases/v0.36.0.md)

![Assistente de instalação com a imagem Android 11 escolhida e o que ela custa](docs/screenshots/pt-br/android11.png)

### Configurações

A partir da v1.0.0, as Configurações (a engrenagem na barra de título, ou **Configurações** na tela da sessão) são uma janela com as categorias à esquerda e uma página por categoria:

| Página | O que ela traz |
|---|---|
| **Exibição** | Taxa de atualização, contador de FPS, opções da janela, no Windows a imagem no painel, e a cor de destaque e os cantos compartilhados com a Home do Android. |
| **Desempenho** | No Windows: o modo de energia de melhor desempenho, o motor de desempenho e o cache de memória Vulkan. |
| **Gráficos** | Modo de renderização, placa de vídeo Vulkan, memória Vulkan compartilhada, os drivers gráficos do Android corrigidos e o OpenGL ES 3.2 pelo ANGLE. |
| **Aparelho** | Modelo do aparelho e câmera. |
| **Jogos** | Perfis de jogos, tradução ARM para jogos ARM e onde rodam os apps de 32 bits. |
| **Áudio** | Onde o som do Android toca. |
| **Atalhos** | Os atalhos de teclado. |
| **Jogar remoto** | Compartilhar quando o Android iniciar e, na transmissão, a resolução máxima, os quadros por segundo, a taxa de bits máxima, a porta e a compressão de vídeo. |
| **Sistema** | Idioma, perfil do Android, pastas do runtime, da imagem e do perfil, saída do launcher, a verificação do boot e as configurações do próprio Android. |

**Salvar** e **Cancelar** ficam embaixo; nada é salvo antes de **Salvar**. Com o Android aberto, uma mudança que só vale quando o Android inicia troca o botão por **Salvar e reiniciar Android**. Um `launcher.json` de uma versão anterior carrega sem mudanças: cada opção manteve a chave salva e o padrão. [Notas da v1.0.0, em inglês](docs/releases/v1.0.0.md)

![A página Exibição das Configurações, com a lista de categorias à esquerda](docs/screenshots/pt-br/settings.png)

Para testar uma tela de alta frequência, abra **Configurações → Exibição → Taxa de atualização**, escolha um valor até a taxa atual do monitor e salve. O Android reinicia. Pela linha de comando, use `boot --refresh-rate 90`. **Usar a taxa do perfil** volta à frequência original do perfil. Em versões compatíveis do Android, escolher mais de 60 Hz também solicita essa taxa para os jogos durante a sessão. Cada jogo pode ter um limite menor. [Medições em um jogo de corrida](docs/game-testing.md#managed-windows-runtime-and-android-refresh-rate)

Para jogar em uma janela menor, marque **Configurações → Exibição → Janela → Ajustar o vídeo ao tamanho da janela** e salve. O player nativo passa a transferir menos pixels por quadro e o jogo continua renderizando na resolução configurada no Android. A tela cheia usa a resolução original. PNG e MP4 preservam essa resolução. O GIF e o JPEG XL animado usam os quadros originais como fonte e cabem em 720 × 720. A opção vem desativada e pode ser alterada durante a sessão. No Windows ela vale enquanto o painel copia os quadros. [Resultados em uma janela menor](benchmarks/stk-1.5/vulkan-end-scene.md#matching-the-screenshot-stream-to-the-windows-panel)

A partir da v0.26.0, no Windows o painel mostra a imagem do próprio motor: o cliente coloca a superfície de imagem do motor dentro da sua janela, e o motor apresenta cada quadro direto na tela ali, sem cópia de quadros. Marcadores dos controles, avisos, menus, diálogos e o editor de controles continuam por cima da imagem ao vivo, e capturas de tela, gravações, clipes, GIFs e o replay instantâneo continuam funcionando. **Configurações → Exibição → Imagem no painel** escolhe entre **Automática (o motor desenha direto na janela)**, o padrão, e **Sempre copiar os quadros**; a mudança reinicia o Android. Quando a superfície do motor não aparece em 30 segundos, deixa de ser utilizável, a imagem dela fica parada enquanto a do Android muda ou a janela do motor para de responder por 3 segundos, o painel volta sozinho a copiar os quadros e explica o motivo em **Configurações → Sistema → Saída do launcher**. Com o motor de um emulador compatível já instalado, e no Linux, o painel copia os quadros como antes. [Se a imagem parecer errada](#solução-de-problemas) · [Notas da versão, em inglês](docs/releases/v0.26.0.md)

Quando o painel copia os quadros, no Windows ele lê a tela do Android de uma região de memória compartilhada com o motor (desde a v0.25.0), em vez de receber os pixels de cada quadro dentro das mensagens gRPC. Não é preciso ligar nada, e nenhum arquivo temporário é usado. Isso foi verificado no PC de testes com Windows e o motor de desempenho compilado à parte, e ainda não com os outros motores. Quando o motor recusa a região, não grava nela, não mostra imagem por ela ou uma leitura falha, o cliente volta sozinho aos quadros dentro das mensagens e explica o motivo em **Configurações → Sistema → Saída do launcher**. No Linux esse caminho nunca rodou com um motor de verdade; por isso fica desligado, a menos que você peça. [A variável que escolhe o caminho](#linha-de-comando-dados-e-logs) · [Se a imagem parecer errada](#solução-de-problemas) · [Notas da versão, em inglês](docs/releases/v0.25.0.md)

No Windows, abra **Configurações → Desempenho → Cache de memória Vulkan** (experimental) para testar um motor SDK preparado. Use **Escolher pasta do motor…** para selecionar a pasta `sdk` ou a pasta que a contém. Depois, salve e reinicie o Android. O motor usa a imagem Android e os dados de aplicativos do perfil selecionado. Para restaurar o motor habitual, clique em **Voltar ao motor padrão** e salve. [Preparar o motor com cache](experiments/whpx-clock/README.pt-BR.md#testar-o-cache-de-memória-vulkan).

<details>
<summary>Ver a página Desempenho</summary>

![A página Desempenho das Configurações no Windows: modo de energia, motor de desempenho e cache de memória Vulkan](docs/screenshots/pt-br/vulkan-cache-settings.png)

</details>

**Configurações → Desempenho → Motor de desempenho** (experimental) escolhe um motor Windows compilado à parte para o perfil. Use **Escolher motor de desempenho…** para selecionar a pasta com `rustemudroid-engine.json` e `sdk`, ligue as opções que o motor oferece, salve e reinicie o Android. A cada início, o RustEmuDroid confere os SHA-256 do motor. Se um arquivo estiver faltando ou tiver mudado, ou se o perfil não usar uma imagem do SDK com **GPU do computador** ou **Automática**, ele informa o motivo e inicia o Android com o motor padrão. **Remover motor de desempenho** volta ao motor habitual, e o início seguinte restaura o `config.ini` do perfil. Cada perfil usa este motor ou o cache de memória Vulkan, não os dois. Antes de voltar para a v0.22.0 ou anterior, remova o motor, salve e inicie o Android uma vez. [Preparar o motor](experiments/whpx-clock/README.pt-BR.md#motor-de-desempenho)

As Configurações mostram uma opção apenas para os ajustes que o motor lista. Depois do boot, **Configurações → Sistema → Saída do launcher** informa quais ajustes o motor confirmou.

| Opção | Padrão | O que faz |
|---|---|---|
| **Ajustes de virtualização do processador** | Ligada | Relógio sincronizado, acesso rápido ao APIC e fim de interrupção paravirtualizado. Em motores que listam `whpx_apic_hv` (v0.24.0), o próprio Windows emula o controlador de interrupções, o que substitui os dois últimos. Se o computador não permitir, o motor mantém os dois e o Android inicia normalmente. |
| **Memória Vulkan com cache** | Ligada | Os jogos escrevem na memória gráfica por um caminho com cache. |
| **Comandos gráficos por memória compartilhada** | Ligada | Os comandos gráficos passam por um anel de memória compartilhada, o que ocupa cerca de um núcleo extra do processador enquanto um jogo roda. Grava `hw.gltransport=asg` no `config.ini` do perfil. |
| **Compor a tela com Vulkan** | Ligada | O computador compõe a tela do Android com Vulkan e o Android usa ANGLE para OpenGL ES. |
| **Núcleos dedicados para o Android** | Ligada | Cada processador virtual recebe um núcleo físico próprio, nunca o núcleo 0. Disponível quando o PC tem mais núcleos físicos que os processadores virtuais do perfil mais dois. |
| **Reduzir proteções do kernel do Android** | Desligada | Desliga as proteções contra falhas do processador e a limpeza de memória dentro do Android. Use só em um perfil dedicado a jogos. |

Na mesma página, em **Energia**, **Modo de energia de melhor desempenho do Windows enquanto o Android estiver aberto** ativa o modo de energia Melhor desempenho do Windows enquanto o Android está aberto e restaura o anterior ao fechar. Funciona com qualquer motor, vem desligado e não é usado na bateria. [Medição mais recente com este motor](#benchmark-mais-recente) · [Séries anteriores e limites](docs/performance-history.pt-BR.md#motor-de-desempenho-em-mailbox-sem-limite)

## Várias instâncias

A partir da v1.1.0, cada perfil é uma **instância**: um Android com os próprios apps, contas e dados, que pode rodar ao mesmo tempo que outras, cada uma na sua janela. A imagem do Android fica no runtime, compartilhada só para leitura; cada instância guarda apenas o que grava. Os perfis de versões anteriores (Original, Android 17 e Android 11) aparecem como instâncias no lugar onde já estavam: nada é movido nem apagado, e só o arquivo `instances.json` é criado na pasta de dados.

Abra o gerenciador **RustEmuDroid Multi** com `rustemudroid manager` (no Windows, também por [Abrir RustEmuDroid Multi.cmd](Abrir%20RustEmuDroid%20Multi.cmd) em uma cópia do código). O botão de menu do gerenciador cria atalhos na área de trabalho e no menu Iniciar (no Linux, no menu de aplicativos), do gerenciador e da [janela remota](#jogar-no-android-de-outro-pc), e `rustemudroid manager --shortcut` faz o mesmo.

A partir da v1.3.0 o gerenciador também fica na bandeja do sistema (a área de notificação no Windows), com o ícone do app. Abrir o RustEmuDroid (a janela de sempre, os atalhos dela ou a janela de uma instância) o coloca lá quando ainda não está, com um ícone por pasta de dados, e fechar a janela do gerenciador o deixa lá. Um clique no ícone abre o gerenciador ou o traz para a frente. O menu dele abre o gerenciador, abre a [janela remota](#jogar-no-android-de-outro-pc) (**Abrir o RustEmuDroid Remote**), inicia cada instância desligada ou traz para a frente a janela de uma aberta, para todas e sai. **Sair** fecha só o gerenciador: as janelas das instâncias continuam rodando, e com Androids em execução ele pergunta antes se deve mantê-los ou parar todos. **Configurações do gerenciador → Manter o gerenciador na bandeja do sistema** desliga isso. No Linux o ícone usa o protocolo StatusNotifierItem pelo D-Bus, sem nada para instalar; numa área de trabalho sem bandeja ele não inicia, e fechar a janela do gerenciador o encerra como antes. [Notas da v1.3.0](docs/releases/v1.3.0.md)

![Gerenciador RustEmuDroid Multi com três instâncias do Android 11](docs/screenshots/pt-br/manager.png)

- **Nova instância** cria um Android limpo a partir de uma imagem instalada ou uma **cópia** de outra instância parada, com resolução (Tablet, Celular, Ultrawide ou Personalizada, cada uma com o DPI), núcleos e memória. A cópia mantém esparsos os arquivos esparsos do Android e ocupa o espaço dos dados, não o tamanho total da imagem.
- A engrenagem de cada linha muda nome, resolução, núcleos, memória e som (**Silenciar o Android**; **Silenciar quando a janela for minimizada**, no Windows) e apaga a instância, com confirmação. Núcleos, memória e tela vão para o `config.ini` da instância, só essas chaves, e valem no próximo início do Android. Copiar e apagar ficam bloqueados enquanto a instância está aberta.
- **Iniciar selecionadas** abre uma janela por instância, com o intervalo escolhido entre uma e outra; **Parar selecionadas** pede a cada janela que desligue o Android e feche, como o botão de fechar; **Organizar janelas** coloca as janelas abertas em grade ou cascata na área livre da tela do gerenciador. No Linux, organizar funciona no X11; no Wayland o sistema não deixa um programa mover as janelas de outro.
- Na janela de cada instância, o botão **Instâncias** da barra de título abre o gerenciador (ou o traz para frente), e as **Configurações** mostram as opções daquela instância: **Exibição → Resolução**, **Desempenho → Núcleos** e **Memória**, **Áudio → Silenciar**. Ali o perfil não pode ser trocado: cada instância abre na própria janela.
- O disco de cada instância é medido (o espaço ocupado de fato pelos arquivos dela), e núcleos, memória e resolução vêm do `config.ini`. O estado é ao vivo: desligada, iniciando ou rodando, com o serial ADB.

![Diálogo Nova instância com imagem, origem, resolução, núcleos e memória](docs/screenshots/pt-br/manager-new.png)

Para várias instâncias ao mesmo tempo, 2 núcleos e 3 GB em cada costumam bastar. Cada sessão escolhe portas de console e ADB livres sem disputar com outra que inicia no mesmo momento, e o ADB de cada janela fica no serial que ela verificou. Com **Núcleos dedicados para o Android** do motor de desempenho, as instâncias prendem os processadores virtuais aos mesmos núcleos; desligue essa opção nas instâncias que rodam juntas. No PC de testes com Windows, duas instâncias do Android 11 com 2 núcleos e 3 GB iniciaram juntas (36,2 s e 28,4 s até `sys.boot_completed=1`), foram organizadas lado a lado e desligaram normalmente em 4 s; a cópia de uma delas levou 2,2 s. Duas instâncias do Android 17 criadas, copiadas, iniciadas, organizadas, paradas e apagadas pelos botões do gerenciador também iniciaram juntas. O motor dá pelo menos 4 GB a cada instância do Android 17, e a lista mostra a memória que ele usou. [Notas da versão, em inglês](docs/releases/v1.1.0.md)

```sh
rustemudroid instances list
rustemudroid instances create "Farm 1" --image android11 --cores 2 --ram 3072 --screen 1280x720@240
rustemudroid instances clone "Farm 1" "Farm 2"
rustemudroid instances start "Farm 1" "Farm 2" --interval 5 --wait
rustemudroid instances arrange --layout grid --per-row 2
rustemudroid instances stop "Farm 1" "Farm 2"
```

`instances` também tem `rename`, `set` (núcleos, memória, tela e som) e `delete --yes`. Uma instância é indicada pelo nome, pelo ID ou pelo número em `instances list`, e `rustemudroid ui --instance <nome>` abre a janela de uma delas.

## Perfis de jogos

A partir da v0.30.0 o cliente aplica sozinho ajustes a alguns jogos, pelo nome do pacote Android: uma tabela embutida que vem com o cliente e as suas próprias entradas em `game-profiles.json`, ao lado do `launcher.json` (elas vêm primeiro). Uma entrada pode valer só para gráficos integrados ou para placa dedicada; o cliente lê no log do motor qual placa ele escolheu para o Android. **Configurações → Jogos → Perfis de jogos** mostra a placa, o perfil em uso enquanto o jogo está em primeiro plano e uma chave por jogo para manter os padrões.

| Ajuste | Quando vale |
|---|---|
| Driver OpenGL ES (`gles_driver`: `angle` ou `native`) | Definido no Android enquanto ele inicia, para todos os jogos da tabela. A partir da v0.32.0, um jogo sem esse ajuste recebe o ANGLE quando o APK dele traz `libUE4.so`, e uma escolha que o cliente adicionou é desfeita quando a entrada sai. Um jogo da versão nova desse motor (encontrado pela biblioteca no APK) recebe o ANGLE quando a instância tem um modelo de aparelho, e todos os apps que você instalou recebem o ANGLE com **Configurações → Gráficos → OpenGL ES 3.2 (pelo ANGLE)**; `native` prevalece nos dois casos. |
| Opções de início (`launch_extras`) | Um jogo aberto sem elas é aberto de novo com elas, uma vez por processo do jogo. |
| Memória Vulkan compartilhada, opções da camada de compatibilidade Vulkan (`vulkan_layer`), taxa de atualização (`refresh_rate`) | Fixados quando o Android inicia. Na primeira vez que o jogo está em primeiro plano sem eles, o cliente pergunta uma vez se reinicia o Android com os ajustes do jogo e abre o jogo de novo; nunca reinicia sozinho. A taxa mínima vale só com o jogo em primeiro plano, no máximo a do monitor. `refresh_rate: 60` (v0.32.0) marca um jogo que mantém 60 quadros por segundo: a 90 ou 144 Hz o reinício oferecido é a 60 Hz. Se você ajustou esse jogo para desenhar mais de 60 nas configurações dele, responda **Agora não**: no teste da v0.33.0 um jogo de arena de batalha ficou em 58 FPS depois do reinício, em vez de 80 a 90 Hz ([notas da v0.33.0, em inglês](docs/releases/v0.33.0.md)). |
| Nome da placa de vídeo (`gpu_identity`) | Desligado, a não ser que uma entrada peça. No Windows, o Vulkan informa esse nome, e opcionalmente os IDs de fabricante e dispositivo, desde o início do processo do jogo, enquanto ele está em primeiro plano; outros apps abertos nesse meio-tempo veem a placa real. |
| Modelo do aparelho (`device`, v0.35.0) | Fixado quando o Android inicia, como os ajustes acima. Um modelo escolhido em **Configurações → Aparelho → Modelo do aparelho** vale para todos os apps do perfil. Veja [modelos de aparelho](docs/game-profiles.pt-BR.md#modelos-de-aparelho). |

A tabela embutida tem três casos medidos no PC de testes: um jogo que precisa do ANGLE em qualquer placa (desde a v0.2.1) e dois jogos em placa integrada, um com memória Vulkan compartilhada (antes parado na tela de carregamento, depois 44,1 FPS) e um iniciado em OpenGL ES 3.0 pelo ANGLE (antes fechava no driver Vulkan do Android, depois 29,9 FPS; o jogo limita a 30). `RUSTEMUDROID_GAME_PROFILES=0` desliga os perfis. Quando um app só tem código de 32 bits, a instalação agora diz isso: a imagem Android roda apenas apps de 64 bits. A partir da v0.36.0 ela também oferece o [perfil Android 11](#apps-só-de-32-bits). [Notas da versão](docs/releases/v0.30.0.md)

A partir da v0.32.0, depois de uma rodada de testes com jogos da Play Store, a tabela também tem quatro jogos que precisam do ANGLE (três paravam no início com “only supports ES 3.1+” ou “only supports OpenGL ES 2”, um desenhava o chão dos mapas preto) e dois jogos que mantêm 60 quadros por segundo com `refresh_rate: 60` (a 90 Hz eles apareciam a 44 e 55 FPS em vez de 47–51 e 59,9). Um jogo do mesmo motor sem perfil é encontrado pelo `libUE4.so` no APK, enquanto o Android inicia ou na primeira vez que ele vem para o primeiro plano, e recebe o ANGLE; uma entrada do usuário com `gles_driver: native` mantém o driver próprio do Android (a partir da v0.33.0 esses jogos também iniciam com ele, com a mesma taxa de quadros e mais uso de processador no teste, por isso a tabela e a regra mantêm o ANGLE). O nome da placa de vídeo agora chega a todos os processos de um jogo (`pacote:nome`). Os pacotes cuja escolha de ANGLE o cliente adicionou ficam registrados ao lado do dispositivo virtual, e a escolha é desfeita quando eles não têm mais motivo para ela; uma escolha feita à mão fica. [Notas da v0.32.0, em inglês](docs/releases/v0.32.0.md)

A partir da v0.35.0 um **modelo do aparelho** faz o Android se apresentar aos apps como um celular topo de linha conhecido: modelo, marca, fabricante, placa e chip, e o nome da placa de vídeo desse celular. A impressão digital do sistema continua a da imagem. Alguns jogos só oferecem as taxas de quadros mais altas em celulares que conhecem. No teste, o jogo de arena (`com.mobile.legends`) ofereceu uma quarta opção de "High Frame Rate" com um modelo. A 120 Hz ele rodou a 89,7 FPS com essa opção, contra 76,5 com a mais alta que oferecia antes. Escolha um modelo para todos os apps de um perfil na lista em **Configurações → Aparelho → Modelo do aparelho**, ou para um jogo com `device` no perfil dele; o Android só reinicia depois que você aceita. Vale para a imagem do Android que o cliente conhece. O [guia de perfis de jogos](docs/game-profiles.pt-BR.md) explica cada campo, como testar e medir um perfil e como contribuir com um. `rustemudroid profiles check` confere o seu `game-profiles.json`, `profiles devices` lista os modelos e `boot --device-model <id>` inicia o Android com um deles. [Notas da v0.35.0, em inglês](docs/releases/v0.35.0.md)

A lista também tem um tablet topo de linha e um celular com outra família de chip e de placa de vídeo, e cada modelo diz nas Configurações e em `profiles devices` para que serve. Usuários avançados podem acrescentar modelos próprios num `devices.json` ao lado do `launcher.json`: cada valor é conferido antes de chegar ao Android, um modelo com erro ou com o id de um embutido é ignorado com o motivo nos detalhes do início, e os outros funcionam como os embutidos ([seus modelos de aparelho](docs/game-profiles.pt-BR.md#seus-modelos-de-aparelho)).

![A página Aparelho das Configurações com um modelo do aparelho escolhido](docs/screenshots/pt-br/device-model.png)

A partir da v0.38.0, depois de uma segunda rodada com jogos da Play Store, a tabela põe um grande jogo de tiro online no driver OpenGL ES do próprio Android com o modelo `phone-a` a 120 Hz (pelo ANGLE ele encerrava quando o nível gráfico era trocado; 29 FPS antes, cerca de 75 FPS depois do reinício), dá 120 Hz a um jogo de tiro com mapa de treino (59,9 FPS antes, 117,2 depois) e põe um RPG no ANGLE (o driver do próprio Android o encerrava durante o logo). O Android prende um jogo a 60 quadros por segundo durante toda a vida do processo se o processo começou antes de os jogos poderem passar de 60; por isso, depois do reinício que um perfil acima de 60 Hz pede, o cliente agora libera os jogos para passar de 60 antes de abrir o jogo, e abre de novo, uma vez, um jogo que começou cedo demais. Com os drivers gráficos corrigidos ou um modelo do aparelho, o modem do Android volta a funcionar: o processo de telefone não para mais de responder a cada poucos segundos. O driver OpenGL ES do próprio Android agora também desenha texturas ASTC guardadas em arrays 2D, que ele mostrava pretas, como o chão dos mapas daquele jogo de tiro. [Notas da v0.38.0, em inglês](docs/releases/v0.38.0.md)

## Ajuda

A partir da v0.34.0 o botão **?** da barra de título abre a Ajuda em **Jogos e perfis**, um guia em linguagem simples de como o cliente cuida dos jogos. Ele mostra os quatro passos entre abrir um jogo e jogar (você abre; o cliente procura um perfil no seu `game-profiles.json` e depois na tabela embutida; um jogo sem perfil cujo APK traz `libUE4.so` recebe o ANGLE e é reaberto uma vez; um reinício, como o de 60 Hz, só é oferecido), onde ficam os perfis nas configurações, os quatro tipos de ajuste e quando recusar a oferta de 60 Hz, os perfis carregados agora e como escrever o seu próprio perfil: o caminho real do arquivo, ao lado do `launcher.json`, um exemplo para copiar e um botão que abre a pasta. No fim estão os problemas da loja e da conta que nenhuma configuração do emulador resolve e outros ajustes úteis. **Configurações → Jogos → Perfis de jogos → Como isso funciona?** abre a mesma página. As outras abas são **Primeiros passos**, **Jogar remoto** (v0.37.0), **Atalhos** e **Sobre**, todas no idioma escolhido nas configurações. [Notas da v0.34.0, em inglês](docs/releases/v0.34.0.md)

![Ajuda aberta em Jogos e perfis, com os quatro passos entre abrir um jogo e jogar](docs/screenshots/pt-br/help.png)

## Jogar à distância

A partir da v0.37.0, o RustEmuDroid compartilha o Android que roda no seu PC com outros aparelhos da rede de casa, e você pode jogá-lo no celular. O app do celular é o **RustEmuDroid Remote**, um APK publicado com cada versão. A imagem e o som vão para o celular, os toques do celular voltam para o Android, e quem está no PC pode continuar jogando ao mesmo tempo. Não há conta nem servidor no meio: o celular fala direto com o PC, com criptografia. [Notas da v0.37.0, em inglês](docs/releases/v0.37.0.md)

### Instalar o app no celular

Você precisa de um celular de 64 bits com Android 8.0 ou mais novo, no mesmo Wi-Fi do PC.

1. No celular, abra a [versão mais recente](https://github.com/felipemarques/RustEmuDroid/releases/latest) no navegador. Em **Assets**, toque em `RustEmuDroid-Remote-v1.10.0-debug-signed.apk` para baixar.
2. Abra o arquivo baixado, pela notificação do navegador ou pela lista de downloads. Na primeira vez, o Android pede para deixar o navegador instalar apps desconhecidos: toque em **Configurações**, ligue **Permitir desta fonte**, volte e toque em **Instalar**. Se o Android avisar sobre um app desconhecido, toque em **Mais detalhes** → **Instalar mesmo assim**: o app não vem de uma loja, e o código dele está neste repositório.
3. Abra o **RustEmuDroid Remote**. Depois você pode desligar de novo a permissão do navegador.

O APK é assinado com uma chave de teste enquanto o projeto não tem uma chave de publicação. O Android pode recusar instalar uma versão mais nova por cima; nesse caso, desinstale o app antes e pareie de novo. O arquivo `.sha256` ao lado do APK traz a soma de verificação.

### Parear o celular e jogar

1. No PC, inicie o Android, clique no ícone **Jogar remoto** (uma tela com ondas) na barra da direita e marque **Compartilhar este Android na rede de casa**. Na primeira vez, o sistema pode perguntar se o RustEmuDroid pode se comunicar pela rede: permita só **Redes privadas**.
2. Clique em **Gerar link de pareamento**. Aparece um código quadrado. Ele funciona uma vez, por 5 minutos.
3. No celular, toque em **Ler o código do PC** e aponte a câmera para ele (permita a câmera na primeira vez). Sem câmera, clique em **Copiar link** no PC, mande o link para o celular e toque em **Colar link**.
4. Confira se o celular e o PC mostram o mesmo número de segurança de 6 dígitos.

A imagem ocupa a tela do celular e gira com ele. Toque nela para jogar; o botão voltar do celular é o **Voltar** do Android. A pequena alça no alto (•••) abre **Voltar**, **Início**, **Recentes**, **Números** (quadros por segundo, atraso, tamanho) e **Desconectar**. Da próxima vez, toque no PC em **PCs pareados** no app, com o compartilhamento ligado. Sair do app encerra a sessão.

![Jogar remoto na Ajuda: o que é, como parear um celular, segurança e o aviso de rede](docs/screenshots/pt-br/remote-help.png)

### Jogar no Android de outro PC

A partir da v1.4.0, o Android de outro PC abre numa janela própria, a **RustEmuDroid Remote**, separada da janela do Android deste PC, que continua rodando. Abra de qualquer um destes jeitos; quando a janela remota da pasta de dados já está aberta, cada um deles a traz para a frente (no Windows) em vez de abrir uma segunda:

- **Abrir o RustEmuDroid Remote** no menu do ícone do RustEmuDroid na bandeja do sistema (a área de notificação no Windows), que toda abertura do RustEmuDroid coloca lá (a não ser que esteja desligado nas configurações do gerenciador).
- **Conectar a outro PC** na janela do RustEmuDroid, na tela da sessão ou na janela **Jogar remoto**.
- O atalho dela. O botão **Criar atalho** da janela remota, embaixo da lista de PCs, cria atalhos **RustEmuDroid Remote** na área de trabalho e no menu Iniciar (Windows) ou uma entrada no menu de aplicativos (Linux, `~/.local/share/applications/rustemudroid-remote.desktop`) e mostra onde; quando eles já existem, o botão vira **Atalho criado**. `rustemudroid remote --shortcut` e o botão de atalhos do gerenciador criam os mesmos atalhos. O atalho abre a janela remota sem iniciar o Android deste PC.
- `rustemudroid remote` num terminal.

Numa cópia do código no Windows, [Abrir RustEmuDroid Remoto.cmd](Abrir%20RustEmuDroid%20Remoto.cmd) compila o cliente e abre a janela, ou a traz para frente.

1. No outro PC, compartilhe o Android e gere um link de pareamento, como para um celular, e copie o link.
2. Na janela remota, cole o link e clique em **Conectar**, ou clique em **Conectar** ao lado de um PC em **PCs pareados**.
3. O Android do outro PC ocupa a janela, com imagem e som. Mouse, teclado e controles jogam com os controles daquele PC para o jogo aberto; quando aquele PC desliga os controles, as teclas vão para o Android como são, como lá. F11 alterna a tela cheia; **Desconectar** volta para a lista.

`rustemudroid remote connect <link>` abre a janela e já conecta. No Linux, a janela toca o som pelo servidor de som do sistema e só carrega a biblioteca de reprodução dele quando o som começa: num sistema sem ela, a janela abre do mesmo jeito, a sessão segue sem som e a barra diz por quê.

### Segurança e limites

- O compartilhamento fica desligado até você marcar. Ligado, o RustEmuDroid espera conexões só nos endereços de rede privada do PC (10/8, 172.16/12, 192.168/16 e endereços IPv6 locais únicos), e só aparelhos pareados ganham uma sessão.
- O pareamento usa o código de uso único. O celular guarda o certificado do PC e o PC guarda o do celular; os dois conferem a cada conexão (TLS 1.3), e a imagem, o som e os toques vão criptografados. O número de segurança mostra que ninguém está no meio.
- Na janela **Jogar remoto**, **Aparelhos pareados** → **Remover** encerra as sessões do aparelho e ele precisa parear de novo; desmarque **Pode controlar** para o aparelho só assistir.
- O RustEmuDroid nunca cria nem muda regras do firewall. Se a rede de casa aparece como pública no PC, mude-a para privada.
- Esta versão funciona só na rede de casa; conexões pela internet não são oferecidas.
- O outro lado também pode ser outro PC: veja [Jogar no Android de outro PC](#jogar-no-android-de-outro-pc). `remote host`, `remote devices list` e `remote devices revoke <id>` fazem o resto pela linha de comando.

**Medido** em 2026-11-30 no PC de testes com Windows (placa de vídeo dedicada, Android 17 em 1600 × 900, a reprodução de uma corrida de kart como jogo). Enquanto um aparelho recebia a transmissão, o jogo desenhou 132,6 quadros por segundo contra 142,4 sem ela, 6,9 % a menos (mediana de nove reproduções de cada em três inicializações; por inicialização, a perda foi de 2,9 % a 8,5 %; um cliente no mesmo PC que recebe a transmissão sem decodificá-la faz o papel do celular). Um cliente que também decodifica no mesmo PC custa 14–17 % ao jogo, então avalie o jogo remoto a partir de outro aparelho. A transmissão chegou ao cliente a 57–59 quadros por segundo, 3 ms depois da imagem da janela. Num emulador de Android 16 no mesmo PC, o app do celular pareou pelo link, mostrou a imagem do painel durante a corrida a 57,8 quadros por segundo, 16 ms depois da imagem da janela (percentil 95 de 28 ms), pelo decodificador do próprio Android, tocou o som, um toque no celular abriu uma página das Configurações no Android do PC, e remover o celular no PC encerrou a sessão dele com uma mensagem. Um celular de verdade no Wi-Fi ainda não foi medido.

![A corrida no app do celular, num emulador de Android](docs/screenshots/remote-phone-game.webp)

## Usar os controles

| Ação | Como usar |
|---|---|
| Encontrar e instalar apps | Busque nas abas **Jogos** e **Aplicativos**. Pressione e segure um cartão para mudar sua categoria. O botão de instalação da barra direita aceita um APK e atualiza a biblioteca. |
| Instalar arrastando | Arraste um ou mais arquivos `.apk` do gerenciador de arquivos para a janela, inclusive sobre a imagem do Android. Eles são instalados um depois do outro no Android dessa janela (que liga antes se estiver desligado, ou assim que ficar pronto), um aviso embaixo mostra cada um e **Abrir** inicia o app. As recusas do Android são explicadas em palavras simples. Pacotes com vários APKs (`.xapk`, `.apks`) ainda não são aceitos. No Linux funciona numa sessão X11; no Wayland use o botão de instalação. |
| Rolar a biblioteca do Android | Com o ponteiro sobre os cartões em **Jogos** ou **Aplicativos**, gire a roda do mouse ou deslize dois dedos na vertical no touchpad. |
| Navegar no Android | O botão de quatro quadrados abre Aplicativos. A barra superior também traz **Voltar**, **Início** e **Aplicativos recentes**. Início retorna à aba Jogos. Ao lado deles, **Fechar todos os aplicativos** (um quadrado com um X) esvazia os Aplicativos recentes com um clique, como o **Limpar tudo** depois do último cartão da visão geral do Android: o Android encerra esses aplicativos e o Início vem para a frente. O Início, o teclado e os serviços do próprio Android continuam rodando. Clique para tocar e arraste para deslizar. |
| Mapear teclado ou controle | Abra o jogo e clique no ícone de teclado. Em **Botão**, clique no ponto de toque e pressione a tecla ou botão físico. Para usar WASD ou o analógico esquerdo, escolha **Direcional**, clique no centro do joystick virtual e ajuste o raio. Clique com o botão direito para remover uma marca. **Salvar** guarda as posições relativas para aquele pacote Android. No Windows, os controles usam XInput. |
| Ajustar mídia | A barra direita permite subir ou baixar o volume de mídia, silenciar, reativar e girar a tela. Segure um botão de volume para alterar vários níveis. A partir da v1.3.0, cada clique também mostra a barra de volume do próprio Android. |
| Usar uma webcam | Em **Configurações → Aparelho → Câmera**, selecione a webcam frontal ou traseira do computador. O índice 0 representa a primeira câmera. Salve e reinicie o Android para aplicar a mudança. Conceda a permissão dentro do aplicativo Android quando necessário. Também há uma câmera frontal simulada. |
| Escolher onde o Android toca o som | **Configurações → Áudio → Saída de áudio** (v0.27.0). **Padrão do sistema** vem selecionado e acompanha a saída padrão do computador, também quando você a troca com o Android aberto; com ele o motor inicia exatamente como antes. Escolha outro dispositivo para mandar o som do Android para ele, salve e reinicie o Android. No Windows, o próprio RustEmuDroid reproduz esse som; no PC de testes um som de toque chegou ao dispositivo sem atraso maior que pela saída do próprio motor. Se o dispositivo salvo estiver desconectado quando o Android iniciar, o Android usa o padrão do sistema e um aviso no canto inferior direito da janela informa. No Windows o mesmo acontece se o dispositivo sumir com o Android aberto, e o som volta para ele quando reaparecer; **Configurações → Áudio** mostra onde toca o som da sessão em andamento. Na linha de comando, `audio-outputs` lista os dispositivos e, no Linux, `boot --audio-output <ID ou nome>` escolhe um. [Como funciona e seus limites](docs/releases/v0.27.0.md) |
| Tela cheia e versão | Pressione **F11**. Aproxime o ponteiro da borda superior ou direita para revelar os controles em tela cheia. A versão aparece na barra de título e na janela **?**. |

![Janela de ajuda com a marca e a versão do RustEmuDroid](docs/screenshots/pt-br/about.png)

**Encerrar Android** desliga a VM e volta ao painel. Ao fechar a janela pelo **X** ou pelo atalho do sistema, o painel exibe **Desligando Android…**, continua respondendo e fecha automaticamente quando a VM termina. Isso também funciona durante a inicialização. Com o painel ocioso, a janela fecha imediatamente.

![Janela aguardando o encerramento do Android](docs/screenshots/pt-br/shutdown.png)

Ao encerrar o Android, a tela da sessão permite iniciar o mesmo perfil novamente com **INICIAR ANDROID**. Ela mostra o mascote, o nome do perfil com uma linha de status e etiquetas que resumem o perfil: núcleos, RAM, resolução, taxa de atualização e modo de renderização. As etiquetas mostram só o que os arquivos do perfil dizem. Abaixo ficam **Configurações**, **Conectar a outro PC** e **Abrir pasta de capturas**. Depois de uma sessão na mesma execução do cliente, um painel **Última sessão** mostra quanto tempo o Android levou para ficar pronto.

![Tela da sessão após encerrar o Android, com INICIAR ANDROID, as etiquetas do perfil e a última sessão](docs/screenshots/pt-br/idle.png)

O caranguejo se movimenta durante a inicialização e o desligamento, na tela Sobre e quando a busca da Home do Android não encontra itens. Durante a partida, a animação fica desativada.

![Prévia da animação do caranguejo na interface](docs/mascot-preview.png)

Clique em **? → Atalhos** na barra de título para ver as teclas disponíveis, o que cada uma faz e quando usá-la.

![Aba Atalhos na ajuda](docs/screenshots/pt-br/shortcuts.png)

## Capturar uma jogada

| Ação | Atalho | Arquivo |
|---|---|---|
| Tirar print | **Ctrl+Shift+S** | PNG na resolução da tela do Android |
| Iniciar ou parar o vídeo | **Ctrl+Shift+R** | MP4 H.264 sem áudio, com alvo de 30 FPS |
| Gravar um momento | **Ctrl+Shift+J** | Os próximos três segundos em JPEG XL animado a 10 FPS |
| Salvar um lance recente | **Ctrl+Shift+H** | Os três segundos anteriores em JPEG XL animado a 10 FPS, com o replay instantâneo ligado |
| Gravar um GIF | Botão GIF na barra lateral | Os próximos três segundos em GIF em loop a 10 FPS |

Para guardar um gol ou uma ultrapassagem que acabou de acontecer, abra o relógio na barra lateral e ative o replay instantâneo **antes** de jogar. Quando estiver pronto, aperte **Ctrl+Shift+H** depois do lance ou salve pelo próprio menu. O replay começa desligado a cada sessão do Android. Desligá-lo descarta o trecho que ainda estava na memória.

![Menu de replay instantâneo no aplicativo em português](docs/screenshots/pt-br/replay.png)

O botão de pasta na barra lateral abre `captures/`, ao lado de `launcher.json`. O Rust grava o PNG diretamente. Para MP4, instale FFmpeg com `libx264`. Para JPEG XL animado, use o codificador `libjxl_anim`. Se o FFmpeg estiver fora do PATH, informe o caminho do executável em `RUSTEMUDROID_FFMPEG`. As animações preservam a proporção da imagem e cabem em 720 × 720. Ao fechar a janela, o cliente aguarda as exportações em andamento.

## Criar um esquema de controle

Abra o jogo e clique no ícone de teclado da barra lateral para abrir **Controles do jogo**. Escolha teclado e mouse ou controle para mostrar as dicas daquele dispositivo. Os dois continuam funcionando. Nesse menu você também pode ajustar a opacidade das dicas e trocar de esquema. Em **Sensibilidade do mouse**, X ajusta o movimento horizontal e Y ajusta o vertical ao mirar ou usar o olhar livre com o mouse. O esquema ativo do jogo guarda os dois valores. Use 1,00 para voltar à velocidade original de um eixo.

![Menu de controles do jogo sobre um jogo de corrida](docs/screenshots/pt-br/controls.png)

**Use vários mapas de controles no mesmo jogo.** Clique em **Gerenciar perfis** no menu do teclado. Escolha **Novo perfil** para começar do zero ou **Duplicar** para copiar as posições e teclas atuais. Dê um nome, como *Veículo*, e clique em **Aplicar**. Em **Editar controles**, arraste os controles para os botões do jogo e clique em **Salvar**. Para trocar durante o jogo, selecione o mapa em **Perfil do jogo** no menu do teclado. Cada jogo lembra o último perfil usado, inclusive depois de fechar o emulador. Em **Gerenciar perfis** também é possível renomear, excluir, importar ou exportar um perfil.

![Gerenciador com dois perfis de controle para um jogo de corrida](docs/screenshots/pt-br/profiles.png)

Durante a partida, pressione **Ctrl+Shift+P** para ativar o próximo perfil salvo do jogo. Depois do último, o atalho volta ao primeiro. O nome aparece na tela para confirmar a troca.

Selecione **Editor de controles** no menu ou pressione **Ctrl+Shift+A**. Arraste um controle da paleta para a tela do jogo e selecione-o para associar uma entrada e ajustar suas propriedades. Para movimento, solte um **Direcional** sobre o joystick virtual do jogo. Em **Configuração do controle**, associe **Cima**, **Baixo**, **Esquerda** e **Direita** individualmente. Clique no centro do direcional para selecioná-lo e arraste a alça no canto inferior direito para ajustar o raio ao tamanho do joystick. A alça e o painel ajustam o mesmo raio. Em **Analógico**, escolha **Esquerdo** ou **Direito** para usá-lo junto com as teclas de direção. Escolha **Desativado** para usar apenas as direções atribuídas. Clique em **Salvar** para aplicar o esquema.

**Teste as teclas do próprio jogo antes de mapear o movimento.** As teclas que nenhum controle usa vão para o Android como são, e alguns jogos leem WASD sozinhos. Um direcional mantém um dedo na tela do jogo enquanto uma tecla de direção está apertada. Numa tela em que o jogo leva o herói até o ponto tocado, como alguns mapas de vila ou do mundo, o herói anda até o lugar do direcional e continua andando depois que você solta, porque o jogo termina o trajeto. Deixe o movimento sem mapa se o jogo já responde a WASD, ou mantenha um perfil sem o direcional para essas telas.

Para mapas que se movem ao arrastar, solte **Rolagem de borda** em uma área livre do mapa e salve. Mova o ponteiro até uma borda da tela do jogo para mover a câmera naquela direção. Em **Configuração do controle**, ajuste as margens e velocidades de cada eixo. Afaste o ponteiro da borda para parar.

Em jogos que respondem a sensores de movimento, adicione **Inclinar**, associe uma tecla ou botão e escolha o eixo X, Y ou Z e um ângulo de −45° a +45° em **Configuração do controle**. Mantenha a tecla ou o botão pressionado para inclinar o dispositivo virtual a partir da orientação atual. Solte para voltar à orientação original. O controle requer suporte a sensores virtuais.

Em jogos com movimento por clique, solte **Analógico MOBA** sobre o direcional virtual e use **Posicionar herói** para marcar a posição do personagem na tela. Clique com o botão direito no destino para mover o direcional naquela direção. Ajuste o raio e a velocidade do herói para o jogo. Atribua **Parar movimento** se quiser interromper um deslocamento. Use **Habilidade MOBA** para mirar uma habilidade a partir do botão dela no jogo.

Coloque **Olhar livre** sobre o controle de câmera do jogo. Atribua cada direção ou habilite **Olhar com o mouse** e segure a tecla atribuída enquanto move o mouse. Para um aplicativo ou mapa que rola ao arrastar, solte **Rolagem** sobre a área e use a roda do mouse sobre a tela do jogo. Ajuste a velocidade e a amplitude e escolha se a rolagem substitui outros mapeamentos da roda.

Para dirigir com um volante na tela, posicione **Girar** no centro do volante e marque **Volante de um toque**. Ajuste o ângulo inicial do toque, o raio e o ângulo de giro. Com ângulo de giro positivo, a tecla principal gira no sentido horário e **Giro inverso** gira no sentido anti-horário. Cada direção mantém um toque até você soltar a tecla. Por padrão, **Girar** usa dois dedos.

A paleta tem 15 opções para 14 tipos de controle. **Roda do mouse** é um **Deslizar** já configurado para uma direção da roda.

![Editor de controles com um direcional W, A, S, D sobre o menu principal de um jogo de corrida](docs/screenshots/pt-br/editor.png)

*O idioma do jogo pode ser alterado nas configurações dele.*

## Compilar o projeto

Instale o Rust estável atual com Cargo. No Windows, instale também as ferramentas de compilação de desktop C++ do Visual Studio e o Windows SDK. No Ubuntu 24.04, prepare as dependências nativas:

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libudev-dev libwayland-dev libxkbcommon-dev libx11-dev libxi-dev libxrandr-dev libxcursor-dev libgl1-mesa-dev
```

```sh
git clone https://github.com/felipemarques/RustEmuDroid.git
cd RustEmuDroid
cargo build --locked --release --features ui
cargo run --locked --release --features ui -- ui
```

No Windows, [Abrir RustEmuDroid.cmd](Abrir%20RustEmuDroid.cmd) compila a versão de produção e abre a janela, ou traz a instância existente para frente. [Abrir RustEmuDroid Multi.cmd](Abrir%20RustEmuDroid%20Multi.cmd) faz o mesmo com o gerenciador de instâncias, e [Abrir RustEmuDroid Remoto.cmd](Abrir%20RustEmuDroid%20Remoto.cmd) com a janela remota. Para compilar apenas a ferramenta de linha de comando, omita `--features ui`. No Linux, a compilação também gera uma pequena biblioteca em C com o `cc` (parte do `build-essential`), que o cliente carrega no motor com as placas de vídeo que precisam dela.

## Linha de comando, dados e logs

```sh
cargo run --locked -- doctor
cargo run --locked -- init --image "system-images;android-35;google_apis;x86_64"
cargo run --locked -- boot --headless --check --gpu auto
cargo run --locked -- boot --help
```

Para usar a imagem Android de um emulador compatível instalado no Windows, com dados separados:

```powershell
cargo run --locked -- --state-dir .rustemudroid/emulator init --system-dir "<pasta do emulador>/system-img"
cargo run --locked --release --features ui -- --state-dir .rustemudroid/emulator ui
```

Use o mesmo `--state-dir` em `init`, `boot` e `ui`. O padrão é `.rustemudroid/windows/` ou `.rustemudroid/linux/` a partir do diretório de trabalho. O `launcher.json` guarda preferências. O perfil ativo contém o AVD e os arquivos `boot-*.log`. O comando `RUSTEMUDROID_FIRST_CONSOLE_PORT` (uma porta par de 5554 a 5584) faz a busca de portas começar mais acima, para sessões de teste que precisam deixar os primeiros pares livres. `boot --check` aguarda `sys.boot_completed=1` e desliga a VM testada. `--timeout` ajusta o limite de boot em segundos. `--engine sdk` seleciona explicitamente o motor do SDK. O RustEmuDroid escolhe portas livres e verifica o caminho do AVD antes de pedir o desligamento.

No Windows, `boot --vulkan-cache-runtime <pasta>` inicia o perfil com um motor de cache Vulkan preparado, e `boot --performance-engine <pasta>` inicia com um motor de desempenho e suas opções padrão, sem a opção do kernel. Os dois não podem ser combinados. O motor de desempenho grava `hw.gltransport` no `config.ini` do perfil e registra as linhas originais em `rustemudroid-performance.json`, ao lado dele. O próximo início sem o motor restaura essas linhas.

```powershell
.\rustemudroid.exe --state-dir 'D:\Android\MyProfile' boot --gpu host --performance-engine 'D:\Android\PerformanceEngine'
```

No Linux, defina `RUSTEMUDROID_AMD_LINUX` antes de abrir o cliente para diagnosticar o tratamento da memória de vídeo nas placas que o usam: `off` inicia o motor como antes da v0.24.1, e `stock`, `full-size` ou `all-types` força esse modo de memória.

Defina `RUSTEMUDROID_VIDEO_TRANSPORT` antes de abrir o cliente para escolher como o painel recebe a imagem (v0.25.0). `inline` mantém cada quadro dentro da sua mensagem gRPC, o caminho da v0.24, no Windows e no Linux. `shared` pede a memória compartilhada; é o que a liga no Linux, onde ela usa um arquivo em `/dev/shm` e nunca rodou com um motor de verdade. Sem a variável, o Windows usa a memória compartilhada e o Linux não.

```powershell
$env:RUSTEMUDROID_VIDEO_TRANSPORT = 'inline'; .\rustemudroid.exe ui
```

`audio-outputs` lista as saídas de áudio do computador, uma por linha: o ID, o nome e, para o padrão do sistema, uma marca (v0.27.0). No Linux, `boot --audio-output <ID ou nome>` toca o Android nessa saída do servidor de som. Um `--audio-output` que não pode ser atendido para antes de iniciar qualquer coisa, com uma mensagem e código de saída 2: nenhuma saída tem esse ID ou nome, as saídas não puderam ser listadas, ele veio junto com `--headless`, ou foi usado no Windows, onde só a janela do RustEmuDroid toca em outro dispositivo (escolha-o em **Configurações → Áudio**).

```sh
./rustemudroid audio-outputs
./rustemudroid boot --audio-output '<ID da lista>'
```

No Windows, `RUSTEMUDROID_PANEL` substitui **Configurações → Exibição → Imagem no painel** para testes (v0.26.0): `engine-child` mostra a superfície de imagem do motor e `frames` copia os quadros. `RUSTEMUDROID_VIDEO_TRANSPORT` escolhe então como os quadros copiados viajam.

## Desempenho e solução de problemas

### Benchmark mais recente

**SuperTuxKart 1.5 em Vulkan sem limite na RTX 4070 Ti SUPER · 1º de dezembro de 2026 · o cliente v0.38.0 publicado.** Em uma sessão que alternou os emuladores na RTX 4070 Ti SUPER, o RustEmuDroid marcou mais do que o BlueStacks, o Kemu e o LDPlayer 14 neste replay e neste PC, tanto com um painel de 1600 × 900 quanto com as janelas maximizadas, pela mediana e pela média. A sessão repetiu passo a passo a série de 29 de novembro abaixo com o cliente novo.

| Emulador | Janela não maximizada | Janela maximizada |
|---|---:|---:|
| **RustEmuDroid v0.38.0**, a superfície do motor no painel | **522,5 FPS** de mediana, 512,2 de média (6 boots, 12 voltas) | **530,9 FPS** de mediana, 510,9 de média (6 boots, 12 voltas) |
| BlueStacks 5 Pie64 · Android 9 | 444,9 FPS de mediana, 425,5 de média (2 boots) | 465,9 FPS de mediana, 465,2 de média (2 boots) |
| Kemu 0.7.1 · Android 16 | 403,6 FPS de mediana, 398,8 de média (2 boots) | 382,2 FPS de mediana, 378,6 de média (2 boots) |
| LDPlayer 14 · Android 14 | 334,3 FPS de mediana, 333,8 de média (2 boots) | 345,6 FPS de mediana, 344,0 de média (2 boots) |
| RustEmuDroid v0.33.0, o mesmo painel | não rodou | 545,9 FPS (1 boot) |

Todos rodaram o replay automático Black Forest do jogo em qualidade alta, com Vulkan e o VSync do jogo desligado (Mailbox, sem limite), a 1600 × 900 no Android (90 Hz; o LDPlayer usa 240 Hz). O PC foi o PC de testes com Windows (Ryzen 9 8945HS; GeForce RTX 4070 Ti SUPER, conectada direto por PCIe e ligada ao monitor principal), no modo de energia Melhor desempenho do Windows, com os dois monitores a 120 Hz (100 Hz em 29 de novembro). O FPS vem do relatório de quadros do próprio jogo; a mediana é o valor do meio entre as voltas e a média é a média das voltas. Os emuladores se alternaram em uma única sessão, das 9h13 às 11h04, com duas voltas medidas por boot depois de uma volta de aquecimento e nenhum outro teste rodando; todas as etapas terminaram e nenhuma foi repetida. Um registro de apresentação (PresentMon) rodou em todas as etapas de todos os emuladores. Outros programas usaram 0,45–0,82 núcleo do computador durante as voltas amostradas, exceto entre cerca de 10h29 e 10h51, quando o Chrome, o compositor da área de trabalho e o programa de acesso remoto estavam mais ocupados (0,95–1,64), durante as voltas mais lentas do BlueStacks, do RustEmuDroid nos dois tamanhos e do Kemu e do LDPlayer maximizados; essas voltas entram na conta. Cada emulador foi colocado na RTX 4070 Ti SUPER e conferido nela como antes. No BlueStacks e no LDPlayer, isso foi feito pondo a preferência gráfica do Windows de cada aplicativo em "Deixar o Windows decidir" durante a sessão e restaurando-a depois; os valores restaurados conferiram com um registro feito antes.

Em 1600 × 900, o RustEmuDroid marcou, pela mediana, 17,4% a mais do que o BlueStacks, 29,5% a mais do que o Kemu e 56,3% a mais do que o LDPlayer 14 (pela média, 20,4%, 28,4% e 53,5%). Maximizado, marcou, pela mediana, 14,0% a mais do que o BlueStacks, 38,9% a mais do que o Kemu e 53,6% a mais do que o LDPlayer 14 (pela média, 9,8%, 34,9% e 48,5%). O BlueStacks maximizado marcou mais do que em 29 de novembro (465,2 contra 405,7) e foi a condição mais estável da sessão; quatro voltas do RustEmuDroid, três delas no trecho mais ocupado, ficaram abaixo da volta mais rápida dele (466,9). Em todos os boots da v0.38.0, 98,8–99,2% das apresentações do motor foram para a tela por flip independente em um plano da placa; todas as apresentações dos outros emuladores foram compostas. Em relação à repetição só com o cliente em 30 de novembro (565,3 e 530,1, médias), a v0.38.0 marcou 9,4% e 3,6% a menos, e o único boot da v0.33.0 nesta sessão marcou 545,9 maximizado, o que um boot só não basta para estabelecer como diferença. **Os limites:** um jogo e um replay em um único PC, com dois boots por condição para os outros emuladores.

A janela Rust era o executável publicado da v0.38.0 (SHA-256 `ce176e2c…c007`), iniciado por um roteiro de laboratório em um perfil Android 17 Google Play descartável, com o ambiente do motor definido e os drivers gráficos do Android corrigidos ligados, como o cliente faz por padrão. O motor de desempenho é compilado a partir do kit de fontes publicado e não faz parte do download; o motor padrão não foi medido. O BlueStacks rodou a variante depurável do pacote do jogo, e os outros o mesmo pacote base. [Registro completo, em inglês: valores por volta com o horário, modos de apresentação, a placa de cada emulador, tamanhos de janela, carga do computador, identidades e a conferência das configurações](benchmarks/stk-1.5/windows-rtx4070-v0380-peers.md)

### Benchmark anterior

**SuperTuxKart 1.5 em Vulkan sem limite na RTX 4070 Ti SUPER · 29 de novembro de 2026 · o cliente v0.29.0 publicado.** Em uma sessão que alternou os emuladores na RTX 4070 Ti SUPER, o RustEmuDroid marcou mais do que o BlueStacks, o Kemu e o LDPlayer 14 neste replay e neste PC, tanto com um painel de 1600 × 900 quanto com as janelas maximizadas. A imagem do painel chegou à tela por um plano da placa de vídeo, e não pelo compositor do Windows, que é a mudança da v0.29.0.

| Emulador | Janela não maximizada | Janela maximizada |
|---|---:|---:|
| **RustEmuDroid v0.29.0**, a superfície do motor no painel | **514,7 FPS** (5 boots, 10 voltas) | **503,1 FPS** (6 boots, 12 voltas) |
| BlueStacks 5 Pie64 · Android 9 | 385,9 FPS (2 boots) | 405,7 FPS (2 boots) |
| Kemu 0.7.1 · Android 16 | 413,6 FPS (2 boots) | 388,5 FPS (2 boots) |
| LDPlayer 14 · Android 14 | 307,5 FPS (2 boots) | 311,4 FPS (2 boots) |
| RustEmuDroid v0.27.3, o mesmo painel | não rodou | 385,7 FPS (1 boot) |

Todos rodaram o replay automático Black Forest do jogo em qualidade alta, com Vulkan e o VSync do jogo desligado (Mailbox, sem limite), a 1600 × 900 no Android (90 Hz; o LDPlayer usa 240 Hz). O PC foi o PC de testes com Windows (Ryzen 9 8945HS; GeForce RTX 4070 Ti SUPER, conectada direto por PCIe e ligada ao monitor principal), no modo de energia Melhor desempenho do Windows. O FPS vem do relatório de quadros do próprio jogo. Os emuladores se alternaram em uma única sessão, das 12h07 às 14h09, com duas voltas medidas por boot depois de uma volta de aquecimento e nenhum outro teste rodando. Um registro de apresentação (PresentMon) rodou em todas as etapas de todos os emuladores. Outros programas usaram 0,60–1,36 núcleo do computador durante as voltas amostradas, exceto em uma volta do RustEmuDroid, com 2,47 enquanto o antivírus do Windows rodava. Cada emulador foi colocado na RTX 4070 Ti SUPER e conferido nela como na série anterior. No BlueStacks e no LDPlayer, isso foi feito pondo a preferência gráfica do Windows de cada aplicativo em "Deixar o Windows decidir" durante a sessão e restaurando-a depois. O Windows listou os dois monitores como ativos o tempo todo; eles podem ter estado desligados na tomada, o que a sessão não tinha como ver.

Em 1600 × 900, o RustEmuDroid marcou 24,5% a mais do que o Kemu, 33,4% a mais do que o BlueStacks e 67,4% a mais do que o LDPlayer 14. A volta mais lenta dele (484,1) ficou acima da volta mais rápida de qualquer outro emulador (436,8). Maximizado, marcou 24,0% a mais do que o BlueStacks, 29,5% a mais do que o Kemu e 61,6% a mais do que o LDPlayer 14, e 30,5% a mais do que o único boot da v0.27.3 na mesma sessão. Em todos os boots da v0.29.0, 98,7–99,0% das apresentações do motor foram para a tela por flip independente em um plano da placa; no boot da v0.27.3, todas foram compostas. Em relação à noite anterior nesta placa, o cliente foi de 384,6 para 514,7 em 1600 × 900 e de 370,4 para 503,1 maximizado. Os outros emuladores marcaram quase o mesmo que naquela noite, ou mais. **Os limites:** um jogo e um replay em um único PC, com dois boots por condição para os outros emuladores.

A janela Rust era o executável publicado da v0.29.0 (SHA-256 `75ccfa98…6a8c`), iniciado por um roteiro de laboratório em um perfil Android 17 Google Play descartável, com o ambiente do motor definido. O motor de desempenho é compilado a partir do kit de fontes publicado e não faz parte do download; o motor padrão não foi medido. Dois boots do cliente em 1600 × 900 não terminaram de iniciar. A repetição do segundo parou na primeira volta medida quando o jogo travou no próprio renderizador Vulkan, e por isso essa condição tem cinco boots em vez de seis. O BlueStacks rodou a variante depurável do pacote do jogo, e os outros o mesmo pacote base. As quatro etapas do BlueStacks completaram as voltas e depois terminaram com código de saída 1 ao fechar o player, como nas séries anteriores. [Registro completo, em inglês: valores por volta, modos de apresentação, a placa de cada emulador, tamanhos de janela, carga do computador, identidades e o que falhou](benchmarks/stk-1.5/windows-rtx4070-v0290-peers.md)

**Repetição com o cliente v0.33.0 publicado · 30 de novembro de 2026.** O mesmo replay na mesma placa, só com o RustEmuDroid (três boots por condição, 14:52–15:19): **565,3 FPS** com o painel de 1600 × 900 e **530,1 FPS** maximizado, 9,8% e 5,4% a mais que a v0.29.0 na série acima (514,7 e 503,1). 98,7–98,9% das apresentações do motor continuaram chegando à tela por flip independente. Nenhum outro emulador rodou nesta sessão, os monitores estavam a 120 Hz em vez de 100 Hz e os drivers gráficos do Android corrigidos estavam ligados (a série da v0.29.0 rodou sem eles); por isso o ganho não se atribui a uma única mudança, e a comparação com os outros emuladores acima continua a mesma. [Registro, em inglês](benchmarks/stk-1.5/windows-rtx4070-v0330-client.md)

### Medições anteriores

Os números abaixo foram medidos em versões anteriores e ficam aqui como histórico. Quando o relatório informa a versão do cliente, ela aparece no texto. [Histórico de desempenho desde o primeiro protótipo](docs/performance-history.pt-BR.md)

**28 de novembro de 2026, à noite · SuperTuxKart 1.5 em Vulkan sem limite na RTX 4070 Ti SUPER · o cliente v0.27.3 publicado.** O RustEmuDroid marcou 384,6 FPS com um painel de 1600 × 900 e 370,4 FPS maximizado, contra 390,9 e 390,1 do BlueStacks, 377,5 e 370,3 do Kemu e 306,8 e 311,0 do LDPlayer 14: empate com o BlueStacks em 1600 × 900 e atrás dele maximizado. [Registro completo, em inglês: valores por volta, a placa de cada emulador, tamanhos de janela, carga do computador, identidades e o que falhou](benchmarks/stk-1.5/windows-rtx4070-child-window-panel-peers.md)

**28 de novembro de 2026, de manhã · SuperTuxKart 1.5 em Vulkan sem limite na RTX 5070 Ti · a versão candidata da v0.26.0.** O RustEmuDroid marcou 443,7 FPS com um painel de 1600 × 900 e 432,1 FPS maximizado, contra 364,9 e 330,0 do BlueStacks, 331,1 do Kemu e 302,1 do LDPlayer 14, com um boot por condição para o BlueStacks e o Kemu. [Registro completo, em inglês: valores por volta, tamanhos de janela, carga do computador, identidades e o que falhou](benchmarks/stk-1.5/windows-rtx-child-window-panel-peers.md)

**27 de novembro de 2026 · SuperTuxKart 1.5 em Vulkan sem limite na RTX 5070 Ti · uma compilação do cliente v0.25.0 feita antes da versão, não o executável publicado.** Uma sessão comparou o caminho do painel por memória compartilhada com o caminho da v0.24 e com o BlueStacks. Ela não estabeleceu uma vantagem sobre o BlueStacks.

| Braço | FPS do jogo | Voltas |
|---|---:|---:|
| BlueStacks 5 Pie64 | 361,0 | 6 |
| RustEmuDroid, painel por memória compartilhada, painel de 800 × 450 | 397,6 | 4 |
| RustEmuDroid, painel por memória compartilhada, painel padrão de 1040 × 585 | 401,0 | 4 |
| RustEmuDroid, quadros dentro das mensagens (o caminho da v0.24), painel de 800 × 450 | 372,4 | 4 |

A carga, o PC e o modo de energia eram os mesmos de cima, com os braços alternados das 10h23 às 11h07, outros programas usando 0,74–1,09 núcleo do computador durante as voltas medidas e **Ajustar o vídeo ao tamanho da janela** ligado. O BlueStacks marcou 361,0 ali contra 419,3 em 26 de novembro, cerca de 14% a menos, sem causa conhecida, por isso aquela sessão não estabeleceu uma vantagem. A janela Rust era uma compilação do commit `a7efd99`, os dois primeiros commits do recurso na v0.25.0 sobre o código da v0.24.0, iniciada por um roteiro de laboratório; o Kemu e o motor padrão não foram medidos. [Registro completo, em inglês: valores por volta, carga do computador, identidades e o que falhou](benchmarks/stk-1.5/windows-rtx-mailbox-shared-memory-panel-bluestacks.md)

**26 de novembro de 2026 · SuperTuxKart 1.5 em Vulkan sem limite na RTX 5070 Ti · cliente RustEmuDroid v0.22.0.** Na série alternada daquele dia, o BlueStacks ficou à frente nos dois modos de energia do Windows.

| Modo de energia do Windows | RustEmuDroid, motor de desempenho | BlueStacks 5 Pie64 | Vantagem do BlueStacks |
|---|---:|---:|---:|
| Equilibrado | 392,9 FPS (2 voltas) | **402,5 FPS** (4 voltas) | 2,4% |
| Melhor desempenho | 393,6 FPS (8 voltas) | **419,3 FPS** (4 voltas) | 6,5% |

Os dois rodaram o replay automático Black Forest do jogo em qualidade alta, com Vulkan e o VSync do jogo desligado (Mailbox, sem limite), a 1600 × 900 e 90 Hz no Android, no PC de testes com Windows (Ryzen 9 8945HS, GeForce RTX 5070 Ti). O FPS vem do relatório de quadros do próprio jogo. Os dois emuladores se alternaram em uma única sessão, das 16h06 às 16h47, com outros programas usando 0,54–0,68 núcleo do computador durante as voltas do RustEmuDroid. O RustEmuDroid rodou a imagem oficial Android 17 Google Play no motor de desempenho compilado à parte, com os ajustes das seis opções, inclusive **Reduzir proteções do kernel do Android**, e com o controlador de interrupções emulado pelo Windows, em um painel de 800 × 450. O BlueStacks rodou o Android 9 no player dele.

A janela Rust era o cliente **v0.22.0**, e um operador de testes aplicou os ajustes do motor em volta dele. Esta é uma comparação histórica em um cliente antigo. As versões v0.23.0 e v0.24.0 trouxeram a forma própria do cliente de aplicar esses ajustes, e a v0.24.1 mudou apenas o comportamento no Linux; nenhuma delas foi medida aqui. O motor de desempenho é compilado a partir do kit de fontes publicado e não faz parte do download. O motor padrão e o Kemu não foram medidos nesta série. O valor do RustEmuDroid em Equilibrado vem de um único boot, porque uma rodada foi recusada no início e um segundo boot foi perdido quando o adb não respondeu a tempo. [Registro completo, em inglês: valores por volta, identidades e o que falhou](benchmarks/stk-1.5/windows-rtx-mailbox-hypervisor-apic-bluestacks.md)

Os testes no Windows comparam as transições de menu e o campo de treino do PUBG, além do replay do SuperTuxKart, nas GPUs dedicada e integrada. Cada resultado identifica a cena, o contador de quadros e as opções gráficas. [Tabela comparativa de FPS](docs/game-testing.md#fps-comparisons-on-the-windows-test-pc)

Para comparar o PUBG no seu PC, meça a mesma cena no RustEmuDroid e no BlueStacks. O coletor informa quantos quadros novos o Android apresentou por segundo e quanto durou a maior pausa entre eles. [Comandos e método de medição, em inglês](docs/game-testing.md#record-a-game-scene-on-your-own-pc)

O [benchmark da Radeon 780M, em inglês](benchmarks/stk-1.5/radeon-780m/README.md), compara a GPU integrada no RustEmuDroid, Kemu e BlueStacks. O relatório inclui os dados de cada corrida e a confirmação da GPU física.

Para comparar as placas no Windows, abra **FPS WW2 URP → Start Game → Level 1**. Escolha uma fonte em **Configurações → Exibição → Contador de FPS** para ver o contador do jogo. Para testar outra cena com Vulkan, abra **andar → Continue → Begin → Skip** e fique de frente para o portão na chuva. Medimos as duas cenas na Radeon 780M e na RTX 5070 Ti. [Resultados do FPS WW2 URP](docs/game-testing.md#radeon-780m-vulkan-compatibility) · [Resultados e download de ANDAR](docs/game-testing.md#andar) · [Todos os testes, em inglês](docs/game-testing.md)

**PUBG e SuperTuxKart no Windows, v0.18.0 e v0.21.1.** Em 1600 × 900 na RTX 5070 Ti, o percurso entre lobby e inventário do PUBG em Balanced/High teve média de 25,20 FPS no RustEmuDroid 0.18.0 e 29,58 no BlueStacks Pie64, medidos no Android. No primeiro fechamento do inventário, a pausa durou 1,60–1,68 s no Android 17 e 0,17 s no Pie64. A 90 Hz na RTX, a mesma versão x86-64 do SuperTuxKart registrou 85,62 FPS no RustEmuDroid 0.21.1, 90,02 no Kemu 0.7.1 e 89,99 no BlueStacks. Foram duas corridas por emulador, em qualidade alta com Vulkan FIFO. Na Radeon 780M integrada, em uma série anterior cujo relatório não informa a versão do cliente, o SuperTuxKart em qualidade alta, com limite de 60 FPS, registrou 59,71 FPS no perfil Android 17 com Vulkan, 59,87 no Kemu e 59,99 no BlueStacks. Os dois últimos usaram OpenGL ES. [Tempos por quadro no PUBG](docs/game-testing.md#pubg-inventory-retest-with-rustemudroid-v0180) · [Configurações e resultados do SuperTuxKart](benchmarks/stk-1.5/radeon-780m/README.md) · [Corridas a 90 Hz na v0.21.1](benchmarks/stk-1.5/windows-current-three-players.md)

### Solução de problemas

- **FPS.** Em **Configurações → Exibição → Contador de FPS**, escolha **Painel Rust** para contar os quadros processados pelo painel ou **Superfície do jogo** para contar os quadros que o Android apresentou para o jogo em primeiro plano; **Desligado** esconde o contador. Clique em **Salvar** para aplicar na hora. Um traço indica que a medição está começando ou que o Android não identificou uma superfície de jogo. Uma cena parada pode marcar zero. No Windows, enquanto o painel mostra a superfície do próprio motor (v0.26.0), ele não processa quadros; por isso **Painel Rust** também mostra a contagem do Android. O contador interno de cada jogo mede sua própria taxa de renderização.
- **Tela preta ou vídeo lento.** Execute `doctor`, confira a placa Vulkan e teste GPU do computador ou Automática. No Linux, a opção **Automática** pode terminar no renderizador por software do emulador; escolha **GPU do computador** para usar a placa de vídeo. Com placa de vídeo, na **Automática** o motor desenha o OpenGL ES com o processador, a menos que o programa `glxinfo` esteja instalado. [O que a Automática escolhe](docs/linux-runtime.md#what-automatic-chooses-on-a-linux-pc-with-a-graphics-card) Software/SwiftShader ajuda a isolar problemas de driver. No Linux, o motor do SDK usa um caminho de compatibilidade GLES para a imagem de um emulador compatível já instalado.
- **Um jogo diz “… only supports ES 3.2+”.** O driver OpenGL ES próprio do Android oferece a versão 3.1; o ANGLE, que desenha o OpenGL ES pelo Vulkan do Android, oferece a 3.2 (na placa dedicada do PC de testes, um programa de teste no Android leu `OpenGL ES 3.2` com todas as extensões da 3.2). Ligue **Configurações → Gráficos → OpenGL ES 3.2 (pelo ANGLE)** na instância, salve e reinicie o Android: todos os apps que você instalou passam a desenhar o OpenGL ES pelo ANGLE, menos os jogos cujo perfil tem `"gles_driver": "native"`, e um app instalado com o Android ligado é aberto de novo uma vez com o ANGLE. Para dar o ANGLE a um jogo só, adicione uma entrada com `"gles_driver": "angle"` ao `game-profiles.json`. A opção vem desligada e precisa da imagem Android 17 com Google Play, do modo **GPU do computador** ou **Automática** e do Vulkan do Android na placa de vídeo; sem isso, os **Detalhes técnicos** dizem que ela não foi aplicada. Jogos da versão nova do motor acima (encontrados pela biblioteca no APK) pedem 3.2 quando a instância tem um modelo de aparelho, porque esse motor então escolhe ajustes genéricos que desligam o Vulkan; nesse caso o cliente dá o ANGLE a eles sozinho. Alguns jogos fecham ou desenham errado pelo ANGLE (nos nossos testes um jogo da versão nova desse motor fechou em 2 s, e um grande jogo de tiro online fechou ao mudar o nível gráfico); as entradas embutidas deles mantêm o driver próprio do Android. [Perfis de jogos](#perfis-de-jogos)
- **Um jogo diz “This device only supports OpenGL ES 2/3 … only supports ES 3.1+” ou “only supports OpenGL ES 2”.** O motor dele não conseguia um contexto OpenGL ES do driver próprio do Android. A partir da v0.33.0 o driver EGL corrigido do Android dá esse contexto (veja as próximas entradas). A partir da v0.32.0 o cliente define sozinho o ANGLE para esse jogo quando o APK dele traz `libUE4.so` e o abre de novo; para um jogo que ele não detecta, adicione uma entrada com `"gles_driver": "angle"` ao `game-profiles.json`, ao lado do `launcher.json`, e reinicie o Android. [Perfis de jogos](#perfis-de-jogos) · [Notas da v0.32.0, em inglês](docs/releases/v0.32.0.md)
- **“Configurações ilegíveis” ao abrir, ou um Android diferente do habitual.** A partir da v0.31.1, um `launcher.json` que não pode ser lido interrompe o início: a janela mostra o arquivo e a linha e a coluna do erro, e o Android espera. Uma causa comum é um caminho do Windows digitado com barras invertidas simples: escreva cada barra invertida duas vezes (`C:\\Users\\...`) ou use barras normais e escolha **Já corrigi, tentar de novo**. **Começar com as configurações padrão** guarda o arquivo antigo como `launcher.json.bad-<data>` ao lado dele. A linha de comando (`doctor`, `init`, `boot`) recusa essa pasta de dados com a mesma explicação. Até a v0.31.0 um arquivo assim era trocado pelas configurações padrão sem aviso e, num PC com um emulador compatível instalado na pasta padrão, o cliente podia criar um perfil novo com a imagem desse emulador e iniciá-lo, sem Google Play. A partir da v0.31.1 esse emulador só é usado quando você o escolhe, e a saída do painel mostra o motor dele a cada início. [Notas da v0.31.1](docs/releases/v0.31.1.md)
- **A imagem no painel parece errada: rasgada, ou com dois quadros misturados.** Quando o painel no Windows copia os quadros (**Sempre copiar os quadros**, motor de um emulador compatível já instalado ou depois de uma volta ao caminho anterior), desde a v0.25.0 ele copia cada quadro de uma memória compartilhada com o motor, e o motor não sincroniza suas gravações com quem lê; por isso um quadro pode, de vez em quando, aparecer rasgado até o seguinte substituí-lo. **Configurações → Sistema → Saída do launcher**, e os **Detalhes técnicos** na tela da sessão, informam o caminho em uso: `Vídeo do painel: memória compartilhada com o motor.`, ou `Vídeo do painel: quadros dentro do canal de controle; a memória compartilhada não foi usada porque …` com o motivo. O cliente volta sozinho aos quadros dentro das mensagens quando o motor recusa a região de memória, não grava nela, não mostra imagem por ela ou uma leitura falha. O caminho novo foi verificado apenas com o motor de desempenho compilado à parte. Para descartá-lo, feche o cliente, defina `RUSTEMUDROID_VIDEO_TRANSPORT=inline` e abra de novo; a linha passa a dizer que a variável desligou a memória compartilhada. No Linux a memória compartilhada fica desligada, a menos que `RUSTEMUDROID_VIDEO_TRANSPORT=shared` esteja definida, e ela nunca rodou com um motor de verdade lá. [A variável](#linha-de-comando-dados-e-logs) · [Como funciona e quais são os limites, em inglês](docs/releases/v0.25.0.md)
- **O painel copia os quadros mesmo com Automática escolhida, ou a imagem do motor parece errada.** A partir da v0.26.0, **Configurações → Sistema → Saída do launcher** e os **Detalhes técnicos** informam o caminho do painel: `Painel: a superfície de imagem do motor, dentro da janela do cliente; …`, ou `Painel: quadros copiados do motor; a superfície do motor não foi usada porque …` com o motivo: a superfície não apareceu em 30 segundos, deixou de ser utilizável, o Windows recusou uma chamada, a imagem dela parou enquanto a do Android mudava ou, a partir da v0.27.1, a área dela ficou de uma cor só enquanto o Android mostrava uma imagem (nos dois casos, nova tentativa 60 segundos depois, no máximo três vezes), ou a janela do motor parou de responder por 3 segundos. A verificação só julga a imagem enquanto o painel está num monitor e nada o cobre. Até a v0.27.1 a superfície ficava preta no painel num computador em que a placa de vídeo que desenha a imagem do motor não tem monitor próprio; a partir da v0.27.2 o painel só muda o tamanho da superfície dentro da janela do motor, o que mantém a imagem, e o painel fica preto por cerca de um segundo a cada mudança de tamanho ([notas da v0.27.2, em inglês](docs/releases/v0.27.2.md)). Em um computador com duas placas de vídeo, até a v0.28.0 a imagem do motor podia ser copiada de uma placa para a outra e composta pelo Windows a cada quadro, o que custava taxa de quadros; a partir da v0.29.0 a janela do motor espera ao lado do monitor que mostra o cliente, então o Windows pode mostrar a imagem na tela sem compô-la, e o painel é redimensionado mais uma vez quando o cliente vai para outro monitor ([notas da v0.29.0, em inglês](docs/releases/v0.29.0.md)). Se o painel ainda fica preto por alguns segundos a cada minuto antes de voltar a copiar os quadros, a superfície do motor não mostra nada naquele computador: escolha **Sempre copiar os quadros** ([notas da v0.27.1, em inglês](docs/releases/v0.27.1.md)). Uma janela pequena do motor aparece por cerca de 0,2 segundo no boot; isso é conhecido e depende de uma mudança no motor. Com a tela em escala de 150% esse caminho só foi verificado em parte. Com um gamepad conectado, o cliente redesenha 60 vezes por segundo, o que custa FPS ao jogo enquanto os marcadores dos controles aparecem. Para descartar esse caminho, escolha **Configurações → Exibição → Imagem no painel → Sempre copiar os quadros** e salve; o Android reinicia com o caminho da v0.25.0. [Como funciona e quais são os limites, em inglês](docs/releases/v0.26.0.md)
- **Testar a GPU integrada no Windows com duas placas de vídeo.** Escolha a integrada em **Configurações → Gráficos → Placa de vídeo Vulkan**. O compositor de tela do Android ainda pode usar a outra GPU para OpenGL. Para usar a integrada nos dois, localize o `qemu-system-x86_64.exe` em execução no Gerenciador de Tarefas, adicione esse executável nas **Configurações → Sistema → Tela → Elementos gráficos** do Windows e selecione a opção com o nome da integrada. Reinicie o Android. A preferência do Windows também vale para outras instâncias que usam o mesmo executável. [Como verificamos as duas seleções](docs/game-testing.md#inventory-on-the-radeon-780m)
- **Falhas na alocação de memória Vulkan em algumas GPUs integradas.** No Windows, selecione o perfil **Android 17 Google Play**, escolha **GPU do computador** ou **Automática** e selecione explicitamente a GPU integrada em **Configurações → Gráficos → Placa de vídeo Vulkan**. Ative **Memória Vulkan compartilhada (gráficos integrados)** em **Configurações → Gráficos → Memória Vulkan** (a opção traz o nome da GPU para a qual foi feita), salve e reinicie o Android. Esta opção experimental vem desativada, vale por perfil e foi verificada com o Android Emulator SDK 37.3.10.
- **Um jogo da versão nova de um motor muito usado fecha uns 25 segundos depois de abrir no Linux.** O log dele termina com `PSO->VulkanPipeline == 0`: o jogo pediu ao Vulkan um pipeline que não pode ser compilado, e o driver Vulkan do Android respondeu de um jeito que o jogo não espera. O cliente do Windows trata isso desde a v0.27.3; o cliente do Linux agora carrega no motor uma pequena camada Vulkan que compila esses pipelines, e o log do motor diz `vulkan guard: pipelines asked to return early are compiled instead` quando ela age. Use o modo **GPU do computador**. `RUSTEMUDROID_VULKAN_GUARD=0` desliga a camada. No WSL2 o jogo fechou assim sem a camada e chegou à primeira fase com ela; ainda não rodou num PC Linux com placa de vídeo. [Detalhes](docs/linux-runtime.md#pipelines-that-games-ask-to-return-early)
- **Jogos fecham ou congelam o Android no Linux com algumas placas de vídeo.** Escolha **GPU do computador**: no Linux, a opção **Automática** pode terminar no renderizador por software do emulador: até a v1.2.0 terminava sempre, porque o cliente iniciava o motor com `-no-window`, e na v1.2.1 ainda terminou assim no WSL. A partir da v0.24.1 o cliente prepara uma proteção da memória de vídeo para o motor e, com a GPU do computador, mostra ao Android a memória de vídeo inteira da placa, em vez da janela pequena que o processador alcança. Os **Detalhes técnicos** mostram uma linha sobre a placa de vídeo no Linux. Se mesmo assim o driver perder o dispositivo, a falha agora aparece como `O driver gráfico perdeu o dispositivo e o motor encerrou (…)`, com o caminho do log. Se o Android parar com uma mensagem sobre a virtualização do processador e a memória de vídeo, ativar **Above 4G Decoding** e **Resizable BAR** no firmware ou usar o Linux 6.13 ou mais novo deve evitar o problema; nenhuma das duas saídas foi medida. O `doctor` mostra o mesmo aviso quando ele se aplica. Tudo isso foi medido em um único PC, com uma placa de vídeo dedicada e Linux 6.8. [Medições e limites, em inglês](docs/linux-runtime.md#amd-graphics-on-bare-metal-linux)
- **`Motor encerrou (exit code: 0xc0000094)` ao abrir um jogo.** O motor parou numa divisão por zero dentro do driver da placa de vídeo. Isso acontece com alguns jogos que usam um formato de textura comprimida que a placa de vídeo não suporta, nos dois caminhos do painel; por isso **Sempre copiar os quadros** e as outras configurações não evitam. A partir da v0.26.1 a falha explica isso nos três idiomas e informa o app que estava aberto. A partir da v0.27.3 o cliente evita o caso conhecido com o motor padrão (próximo item); nos outros, inicie o Android de novo e deixe esse jogo fechado. [Notas da versão](docs/releases/v0.26.1.md)
- **Um jogo Vulkan encerra o motor cerca de 20 segundos depois de abrir.** Até a v0.27.2, no Windows, alguns jogos Vulkan encerravam o motor de 20 a 26 segundos depois de abertos, com uma divisão por zero dentro do driver da placa de vídeo (a falha acima), ou paravam sozinhos e voltavam à tela inicial. A partir da v0.27.3 o cliente coloca uma pequena camada de compatibilidade entre o motor e o carregador Vulkan, com o motor padrão e os motores compilados a partir dele, que trata os dois pedidos que causavam isso; o log do motor mostra uma linha começando com `vulkan guard:` quando ela age, e os **Detalhes técnicos** dizem o motivo se a camada não pôde ser instalada. Para iniciar o motor sem ela, defina `RUSTEMUDROID_VULKAN_GUARD=0` no ambiente do cliente. [Notas da v0.27.3, em inglês](docs/releases/v0.27.3.md)
- **Um jogo Vulkan encerra o motor quando a partida começa, um jogo OpenGL ES mostra só os menus sobre uma cena preta, ou um jogo para no início porque não recebe um contexto OpenGL ES, ou o chão de um jogo no driver OpenGL ES do próprio Android fica preto.** Quatro falhas dos próprios drivers gráficos da imagem do Android 17 causam isso: o driver Vulkan passa ao motor um valor indefinido de algumas atualizações de descritores, e o motor encerra; o codificador OpenGL ES recusa alvos de cor de meia precisão no OpenGL ES 2 e descarta todo desenho neles; corrigido a partir da v0.33.0, o driver EGL recusa `EGL_CONTEXT_FLAGS_KHR` igual a 0, que os jogos de um motor muito usado passam ([notas da v0.33.0, em inglês](docs/releases/v0.33.0.md)); e, corrigido a partir da v0.38.0, a biblioteca de entrada do OpenGL ES manda ao host sem decodificar as texturas ASTC guardadas em arrays 2D, e uma placa de vídeo sem ASTC as desenha pretas ([notas da v0.38.0, em inglês](docs/releases/v0.38.0.md)). A partir da v0.31.0 o cliente inicia o Android com uma cópia corrigida dos dois drivers quando o perfil usa a imagem Android 17 x86_64 da build CE2A.260420.051.A2: ele grava uma cópia do disco vendor da imagem com as bibliotecas trocadas (quatro a partir da v0.38.0) na pasta do dispositivo virtual do perfil (`vendor-qemu.img`, cerca de 74 MB) e, na pasta `guest-drivers` do perfil, uma cópia descompactada do ramdisk de primeiro estágio que monta `/vendor` a partir desse disco (cerca de 3,4 MB). A partição de sistema, os dados de verificação dela e as propriedades da build ficam como estão; outras imagens e os motores de outros emuladores instalados não mudam. Os **Detalhes técnicos** mostram `Drivers gráficos do Android: versão corrigida do Vulkan e do OpenGL ES` com a imagem, ou o motivo de os drivers da imagem estarem em uso. Para voltar a eles, desmarque **Configurações → Gráficos → Drivers do Android → Drivers gráficos do Android corrigidos** no perfil, ou defina `RUSTEMUDROID_GUEST_DRIVERS=0` no ambiente do cliente. As bibliotecas são compiladas a partir das fontes dos drivers por `native/android/guest-drivers/build-guest-drivers.sh`, que também registra as licenças. [Medições, em inglês](docs/game-testing.md#corrected-android-graphics-drivers) · [Compilação, em inglês](native/android/guest-drivers/README.md)
- **Sem som, ou o som toca em outro dispositivo.** Com **Padrão do sistema** o próprio motor toca na saída padrão do computador. Com outro dispositivo escolhido, no Windows quem toca o som é a janela do RustEmuDroid: **Configurações → Áudio** mostra onde toca o som da sessão em andamento e por quê, e **Configurações → Sistema → Saída do launcher** lista cada mudança (`O som do Android passou para a saída padrão do sistema.`, `O som do Android voltou para …`, `O som do Android não está tocando. …` com o motivo). Um dispositivo desconectado ou desativado com o Android aberto é substituído pela saída padrão, e o som volta para ele poucos segundos depois que ele reaparece. Para descartar o reprodutor da janela, escolha **Padrão do sistema**, salve e reinicie o Android: o motor volta a tocar o próprio som como antes da v0.27.0. [Como funciona e seus limites](docs/releases/v0.27.0.md) A partir da v1.2.1, no Linux o painel inicia o motor com uma janela escondida, que toca som; até a v1.2.0 ele usava o motor sem janela, que não tem som. A janela escondida precisa de um servidor X (`DISPLAY`, que a maioria das sessões Wayland também oferece) e das bibliotecas do sistema usadas pela janela do motor, como `libxkbfile.so.1`, `libSM.so.6`, `libICE.so.6` e a `libpulse.so.0` do servidor de som. Se faltar alguma, o Android abre assim mesmo, sem som, e um aviso no canto inferior direito da janela lista as bibliotecas a instalar (no Ubuntu: `sudo apt install libxkbfile1 libsm6 libice6 libpulse0`); depois, reinicie o Android. [Notas da v1.2.1, em inglês](docs/releases/v1.2.1.md)
- **Vários dispositivos ADB.** Liste-os com `adb devices -l` e direcione o diagnóstico com `adb -s <serial>`. O serial ativo aparece na saída do launcher.
- **Um grande jogo de tiro online fecha ao iniciar no Android 17 Google Play.** A partir da v0.2.1, o launcher seleciona o driver ANGLE integrado para esse jogo nessa imagem x86-64 com suporte a Vulkan e renderização automática ou pela GPU do computador. Uma preferência existente para o jogo tem prioridade. No Linux, a v0.13.3 deixa de adicionar a preferência quando o log da sessão confirma que o Vulkan selecionou um dispositivo de CPU. Na GPU dedicada do PC de testes, isso resolveu a falha no driver EGL ao apresentar um quadro. [Seleção de driver por aplicativo no Android](https://developer.android.com/games/develop/vulkan/overview)
- **O mesmo jogo de tiro fica nos logos de abertura na imagem Android 16 de um emulador compatível.** Abra **Configurações → Jogos → Jogos ARM**, ative **Tradução ARM leve para jogos ARM** e salve. A opção só aparece com a imagem Android 16 desse emulador no perfil Original. Se o Android estiver aberto, use **Salvar e reiniciar Android**. No perfil Original do RustEmuDroid, o build 21718 chegou ao aviso de atualização em 56 segundos e depois à tela de boas-vindas. Em um perfil novo no próprio player desse emulador, o mesmo build fechou antes do lobby nos dois modos de tradução. O ajuste vale para todos os aplicativos ARM durante essa inicialização. [Teste no perfil Original](docs/game-testing.md#pubg-startup-on-kemu-android-16) · [Teste no player do emulador](benchmarks/pubg-mobile/windows-kemu-qt-21718.md)
- **Jogos ausentes depois de trocar o perfil.** Volte ao perfil onde os instalou. Instalações novas começam sem seus jogos ou contas.

## Arquitetura e testes

| Componente | Responsabilidade |
|---|---|
| [Interface desktop](src/ui.rs) | Rust, eframe/egui e Glow. Gerencia a janela, os controles, as configurações e a tela de encerramento. |
| [Protótipo com GPUI](experiments/README.md) | Uma janela Rust separada exibe o Android ao vivo. Ao reproduzir a mesma gravação do kart nos dois visores publicados, na GPU integrada do PC de testes, o Windows registrou 71,18 apresentações/s com GPUI e 82,50 com Glow, usado na interface atual. [Medições](experiments/results/windows-viewers-stk-presentmon.md#published-gpui-lab-v011) · [Ver a interface](experiments/screenshots/gpui-pt-BR.png) |
| [Ciclo de vida da VM](src/android.rs) | Localiza o SDK e as imagens, cria o AVD, inicia o motor escolhido e aguarda o fim do processo. No Windows, também confere e inicia o motor de cache ou de desempenho escolhido para o perfil. No Linux, prepara a proteção da memória de vídeo para as placas que precisam dela e lê o log do motor para detectar a perda do dispositivo gráfico ou uma VM congelada. |
| [Proteção da memória de vídeo](native/linux/userptr_guard.c) | Pequena biblioteca em C para Linux, compilada junto com o cliente e carregada no motor quando a placa de vídeo do computador precisa dela. |
| [Vídeo e entrada](src/display.rs) | Assina `EmulatorController.streamScreenshot` pelo gRPC local autenticado, guarda o quadro RGBA pendente mais recente e encaminha eventos de toque e teclado. No Windows, o painel mantém por padrão a superfície de imagem do motor como janela filha, então o motor apresenta direto na janela do cliente; o cliente desenha suas sobreposições acima dela numa janela em camadas, vigia se o motor responde e se a imagem está viva, e volta sozinho aos quadros copiados (v0.26.0). Quando os quadros são copiados, no Windows o motor grava cada quadro em uma região de memória nomeada que o cliente cria, e as mensagens apenas o anunciam (v0.25.0, verificado com o motor de desempenho). No Linux, e sempre que o motor recusa a região, não grava nela, não mostra imagem por ela ou uma leitura falha, os pixels viajam dentro das mensagens. [Superfície do motor](src/display/engine_window.rs) · [Região compartilhada](src/display/shared_frames.rs) · [Quando ela é usada e quando o cliente volta ao caminho anterior](src/display/adaptive_video/shared.rs) |
| [Saída de áudio](src/audio_output.rs) | Lista as saídas de áudio do computador e planeja o início do motor para a escolhida: nada muda com o padrão do sistema, `QEMU_PA_SINK` no Linux, `-no-audio` no Windows. Lá a janela toca o fluxo de áudio do motor no dispositivo escolhido, passa para a saída padrão e volta, e para o fluxo do dispositivo depois de 5 segundos de silêncio (v0.27.0). [Reprodutor](src/audio_output/windows.rs) · [Escolha do dispositivo](src/audio_output/windows/route.rs) · [Fluxo do motor](src/display/audio.rs) |
| [Instâncias](src/instances.rs) | A lista `instances.json`, os perfis de versões anteriores no lugar onde estão, criar, copiar (arquivos esparsos continuam esparsos), renomear e apagar, as chaves do `config.ini` de cada instância, o espaço medido em disco e os pedidos às janelas para fechar ou se mover. [Gerenciador](src/ui/manager.rs) · [Lado da janela](src/ui/instance_window.rs) · [Linha de comando](src/instances/cli.rs) |
| [Home do Android](android/home) | Activity nativa com as abas Jogos, Aplicativos e Tema. Consulta o PackageManager, exibe banners ou ícones dos apps e registra as próprias aberturas para **Continuar jogando** e a ordem de Jogos. Troca a cor de destaque e os cantos com o cliente por um broadcast do ADB e leva Inter e Space Grotesk sob a SIL Open Font License. O cliente instala o APK de desenvolvimento embutido via ADB. |

Execute `cargo test --locked --features ui` para rodar a suíte offline. No Linux, ela também compila e executa o teste próprio da biblioteca de proteção da memória de vídeo, o que exige um compilador C. O [workflow do GitHub Actions](.github/workflows/build.yml) testa e compila executáveis release para Windows e Ubuntu x86-64 em pushes, pull requests e execuções manuais. Os testes com Android real precisam de um AVD local. Para repetir o teste de fechamento da janela no Windows, aponte `RUSTEMUDROID_TEST_STATE` para o diretório absoluto de um perfil ocioso e execute `cargo test --locked --features ui real_window_paints_until_android_exits -- --ignored --nocapture`.

Para recompilar a Home, instale um JDK, o `android.jar` de uma plataforma e o Android Build-Tools. Use `python android/home/build.py <android.jar> <diretório-do-build-tools>`. O script usa `~/.android/debug.keystore` por padrão e aceita `--keystore` e `--alias`. Para atualizar uma instalação existente, mantenha a chave de assinatura e incremente o código da versão no manifesto e na [verificação de instalação](src/controls.rs).

## Licença

O RustEmuDroid é software livre sob a GNU Affero General Public License, somente a versão 3 (`AGPL-3.0-only`). O texto completo está em [LICENSE](LICENSE). Quem modificar o RustEmuDroid e deixar outras pessoas usarem essa versão pela rede precisa oferecer a elas o código-fonte dela. As dependências em Rust mantêm as próprias licenças; o [deny.toml](deny.toml) lista as licenças permitidas, e o workflow de compilação confere cada uma.
