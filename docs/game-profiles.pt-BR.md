# Perfis de jogos

[English](game-profiles.md) · [Español](game-profiles.es-ES.md) · [README](../README.pt-BR.md#perfis-de-jogos)

Um perfil de jogo é um pequeno conjunto de ajustes que o RustEmuDroid aplica sozinho a um jogo, encontrado pelo nome do pacote Android do jogo. Os perfis corrigem jogos que não abrem, desenham errado ou rodam mais devagar do que poderiam com os padrões do cliente. Esta página explica cada campo, como o cliente escolhe uma entrada, como testar um perfil no seu computador, como medir o resultado e como incluí-lo na tabela que vem com o cliente.

## De onde vêm os perfis

| Origem | Arquivo | Quem edita |
|---|---|---|
| Tabela embutida | [`src/game_profiles/table.json`](../src/game_profiles/table.json), compilada no cliente | Contribuidores, por pull request |
| Suas entradas | `game-profiles.json` ao lado do `launcher.json` na pasta de dados (`--state-dir`; por padrão `.rustemudroid/windows/` ou `.rustemudroid/linux/`) | Você |
| Modelos de aparelho | [`src/game_profiles/devices.json`](../src/game_profiles/devices.json), compilado no cliente | Contribuidores |
| Seus modelos de aparelho | `devices.json` ao lado do `launcher.json` na pasta de dados, lido pelo cliente antes de cada início do Android ([detalhes](#seus-modelos-de-aparelho)) | Você |

Os dois arquivos de perfis têm o mesmo formato, descrito pelo JSON Schema [`src/game_profiles/schema.json`](../src/game_profiles/schema.json). **Configurações → Jogos → Perfis de jogos** lista cada entrada com sua origem, marca a que está em uso enquanto o jogo está em primeiro plano e tem uma chave por jogo: um jogo desligado não recebe nada de nenhum perfil. `RUSTEMUDROID_GAME_PROFILES=0` no ambiente do cliente desliga todos os perfis.

## O arquivo

```json
{
  "version": 1,
  "profiles": [
    {
      "package": "org.example.racing",
      "card": "integrated",
      "why": "Ficava na tela de carregamento sem memória Vulkan numa placa integrada; com memória Vulkan compartilhada a primeira pista rodou a 45 FPS (v0.35.0).",
      "shared_vulkan_memory": true
    },
    {
      "package": "org.example.arena",
      "card": "any",
      "why": "Fica em 60 FPS; a 90 Hz aparecia a 45 FPS, a 60 Hz a 58 FPS (v0.35.0).",
      "refresh_rate": 60
    }
  ]
}
```

`version` é a versão do formato (1). Um arquivo de versão mais nova ainda é lido, nas chaves que este cliente conhece. Cada entrada precisa de `package` e de pelo menos um ajuste.

## Campos

| Campo | Valores | O que faz | Quando vale |
|---|---|---|---|
| `package` | Nome do pacote Android, como `org.example.game` | Para qual jogo é a entrada. Todos os processos do pacote contam, inclusive os `pacote:nome`. | — |
| `card` | `any` (padrão), `integrated`, `dedicated` (`discrete` é lido como `dedicated`) | Limita a entrada a uma classe de placa de vídeo. O cliente lê no log do motor qual placa ele escolheu para o Android. | — |
| `why` | Texto | A evidência da entrada, para pessoas. O cliente não lê. Obrigatório na tabela embutida (veja [Contribuir](#contribuir-com-um-perfil-para-a-tabela-embutida)). | — |
| `gles_driver` | `angle` ou `native` | O driver OpenGL ES do Android por app: o ANGLE, que desenha o OpenGL ES pelo driver Vulkan do Android, ou o driver da própria imagem. | Definido no Android enquanto ele inicia, antes de o jogo abrir. |
| `launch_extras` | Objeto de nomes e valores de texto, como `{"unity": "-force-gles30"}` | Extras de texto da intent que abre o jogo, para motores que leem a linha de comando de uma delas. Os valores não podem ter aspas, barra invertida, `` ` `` nem `$`. | Quando o jogo abriu sem eles, o cliente o abre de novo com eles, uma vez por processo do jogo. |
| `shared_vulkan_memory` | `true` ou `false` | Inicia o motor com a memória Vulkan do Android compartilhada com o computador, para jogos que ficam sem memória Vulkan em gráficos integrados. | Fixo quando o Android inicia: oferta de reinício (abaixo). |
| `vulkan_layer` | Lista de nomes de opções | Opções da camada de compatibilidade Vulkan entre o motor e o driver Vulkan do computador (Windows). | Fixo quando o Android inicia: oferta de reinício. |
| `refresh_rate` | 60 a 240 | Acima de 60: a taxa da tela do Android para um jogo que desenha mais de 60 quadros por segundo. Com o jogo em primeiro plano o cliente também define a taxa mínima do Android na maior entre 90, 120 ou 144 Hz que o monitor mostra. O Android prende um jogo em 60 quadros por segundo enquanto o processo dele durar quando o processo começa antes disso; por isso, depois do reinício o cliente define a taxa mínima antes de abrir o jogo, e um jogo aberto de outro jeito é aberto de novo uma vez. `60` marca um jogo que fica em 60 quadros por segundo: numa taxa que 60 não divide (90, 144 Hz) esse jogo aparece com menos quadros, então o reinício oferecido é a 60 Hz. | Fixo quando o Android inicia: oferta de reinício. |
| `gpu_identity` | `{"name": "...", "vendor_id": ..., "device_id": ...}`; os IDs são opcionais, números ou textos hexadecimais como `"0x1234"` | O nome da placa de vídeo, e opcionalmente os IDs de fabricante e de dispositivo, que o Vulkan informa enquanto os processos do jogo rodam (Windows). Pelo ANGLE o texto do renderizador OpenGL ES traz o mesmo nome. Os outros apps veem a placa real. | Desde o início do processo do jogo, enquanto ele está em primeiro plano. |
| `device` | O id de um modelo de aparelho, como `phone-a` (`rustemudroid profiles devices` lista todos) | O modelo de celular que o Android informa aos apps: modelo, marca, fabricante, aparelho, produto, placa e chip, e o nome da placa de vídeo desse modelo. Veja [Modelos de aparelho](#modelos-de-aparelho). | Fixo quando o Android inicia: oferta de reinício. |

### A oferta de reinício

Ajustes fixos no início do Android não mudam com ele rodando. Na primeira vez que um jogo vem para a frente e o Android em execução não tem os ajustes dele, o cliente pergunta uma vez por execução se deve reiniciar o Android com eles, e abre o jogo de novo depois. Ele nunca reinicia sozinho. **Agora não** mantém o Android em execução. O reinício mantém os ajustes do Android em execução e acrescenta os do jogo; o Android fica com eles até o próximo início.

## Qual entrada vale

1. As suas entradas vêm antes das embutidas: uma entrada sua para um pacote substitui todas as entradas embutidas desse pacote, qualquer que seja a placa.
2. Dentro de cada arquivo, uma entrada para a classe de placa que o motor escolheu (`integrated` ou `dedicated`) vem antes de uma entrada para qualquer placa (`any`).
3. Um jogo desligado em **Configurações → Jogos → Perfis de jogos** não recebe ajuste de nenhuma entrada, e a escolha de driver OpenGL ES que o cliente fez para ele é desfeita.

Para deixar um jogo nos padrões quando a tabela embutida tem uma entrada para ele, desligue-o nas Configurações, ou crie uma entrada sua com um ajuste inofensivo, como `"gles_driver": "native"` quando a entrada embutida escolhe o ANGLE.

### A regra da biblioteca do motor

Alguns jogos recusam o driver OpenGL ES do próprio Android por causa do jeito que o motor deles pede um contexto. Um jogo cujo perfil não escolhe `gles_driver` recebe o ANGLE quando o APK traz `libUE4.so`. Um jogo da versão nova desse motor, encontrado pela biblioteca no APK, também recebe o ANGLE quando a instância tem um modelo de aparelho: com um modelo que ele não conhece, esse motor escolhe ajustes genéricos que desligam o Vulkan e então pede OpenGL ES 3.2, que o driver próprio do Android não oferece (ele oferece o 3.1). Sem modelo de aparelho nada muda para esses jogos. A opção **Configurações → Gráficos → OpenGL ES 3.2 (pelo ANGLE)** dá o ANGLE a todos os apps que você instalou naquela instância. Em todos os casos, uma entrada com `"gles_driver": "native"` mantém o driver próprio do Android. O cliente procura as bibliotecas enquanto o Android inicia e na primeira vez que um app vem para a frente, e abre esse app de novo depois de escolher o ANGLE. Uma escolha feita pelo cliente fica guardada ao lado do dispositivo virtual e é desfeita quando o jogo não tem mais motivo para ela (desligado, ou um perfil com `"gles_driver": "native"`). Uma escolha que você fez à mão no Android fica.

## Modelos de aparelho

Alguns jogos só oferecem as taxas de quadros ou as opções de qualidade mais altas em celulares que conhecem. Um modelo de aparelho é uma predefinição em [`devices.json`](../src/game_profiles/devices.json) que faz o Android informar aos apps um celular topo de linha conhecido:

- `android.os.Build.MODEL`, `BRAND`, `MANUFACTURER`, `DEVICE` e `PRODUCT` (`ro.product.model`, `.brand`, `.manufacturer`, `.device`, `.name`);
- `Build.BOARD`, `Build.SOC_MANUFACTURER` e `Build.SOC_MODEL` (`ro.product.board`, `ro.soc.manufacturer`, `ro.soc.model`);
- o nome da placa de vídeo do celular, pela mesma camada Vulkan do `gpu_identity`, para todo app que abre uma janela (o `gpu_identity` do próprio app vem primeiro).

A impressão digital do sistema (build fingerprint) continua a da imagem, então a loja e a conta conectada veem o mesmo sistema. `ro.hardware` e `ro.board.platform` ficam como estão, porque o Android carrega os drivers de hardware por esses nomes. O motor não muda: os valores vão para dois arquivos do perfil que o cliente já prepara para os drivers gráficos corrigidos, um arquivo de propriedades no ramdisk de primeiro estágio do perfil (`system/etc/ramdisk/build.prop`, que o Android lê antes dos arquivos das partições) e o `build.prop` da cópia da partição vendor do perfil. Por isso um modelo de aparelho só funciona com as imagens do Android que o cliente conhece (hoje a imagem Android 17 x86-64 da build CE2A.260420.051.A2) e com o motor padrão; nos outros casos os detalhes do início dizem por que ele não foi aplicado, e nenhum reinício é oferecido por ele.

Escolha um modelo para todos os apps de um perfil em **Configurações → Aparelho → Modelo do aparelho**, ou para um jogo com `device` no perfil dele. O modelo de um jogo pede um reinício quando o Android está com outro modelo; o reinício o mantém até o próximo início. Na linha de comando, `boot --device-model <id>` inicia o Android com um modelo.

| Id | Nome | Bom para |
|---|---|---|
| `phone-a` | Celular topo de linha A · GPU móvel mais recente | Jogos que só oferecem taxas de quadros altas ou os gráficos máximos a celulares que conhecem |
| `gaming-phone-b` | Celular gamer B · GPU móvel mais recente | Jogos que guardam as opções de taxa de quadros mais altas para celulares gamer com tela rápida |
| `phone-c` | Celular topo de linha C · GPU móvel da geração anterior | Jogos cuja lista de celulares conhecidos é mais antiga e ainda não traz o chip mais recente |
| `tablet-d` | Tablet topo de linha D · GPU móvel da geração anterior | Tablet: jogos que dão a tablets conhecidos opções próprias de qualidade, resolução ou layout |
| `phone-e` | Celular topo de linha E · outra família de chip e de GPU | Jogos que só liberam as opções máximas para chips desta outra família, ou para comparar como um jogo trata outra GPU |

As Configurações e `rustemudroid profiles devices` mostram a linha "bom para" embaixo de cada modelo.

Bom saber:

- Um jogo pode manter as opções que encontrou no primeiro início com outro modelo, ou voltar aos padrões dele para o novo. Confira as configurações do jogo depois de um reinício.
- O Android define o nome do aparelho, que aparece em alguns apps e na rede local, a partir do modelo no primeiro início. Ele não volta sozinho.
- O modelo não é uma certificação: a loja ainda pode dizer que um jogo não é compatível com o aparelho.
- Jogos que leem o nome da placa de vídeo pelo driver OpenGL ES do próprio Android veem a placa do computador; com `"gles_driver": "angle"` veem a do modelo.
- O `tablet-d` apresenta um tablet pelo modelo e pelo chip; o tamanho e a densidade da tela que o Android informa continuam os da instância, então um jogo que escolhe o layout só pelo tamanho da tela não muda.
- O `phone-e` informa uma placa de vídeo de outra família que a dos outros modelos. Só o nome da placa muda: os IDs de fabricante e de placa continuam os do computador em todo modelo, então os drivers do Android e o ANGLE seguem os próprios caminhos. Um jogo que escolhe ajustes pela família da placa pode escolher outros com ele, melhores ou piores: compare antes de deixá-lo num jogo.
- A regra que dá o ANGLE aos jogos da versão mais nova do motor quando o Android tem um modelo de aparelho vale para todo modelo, embutido ou seu.

### Seus modelos de aparelho

Usuários avançados podem acrescentar modelos num `devices.json` ao lado do `launcher.json` na pasta de dados, a mesma do `game-profiles.json`. Ele tem o formato do [`devices.json`](../src/game_profiles/devices.json) embutido, descrito pelo JSON Schema [`devices.schema.json`](../src/game_profiles/devices.schema.json). Os modelos dele aparecem depois dos embutidos em **Configurações → Aparelho → Modelo do aparelho**, marcados como *personalizado*, e funcionam com `boot --device-model <id>` e com `device` num perfil. O cliente lê o arquivo de novo quando as Configurações abrem e antes de cada início do Android, então uma mudança vale no próximo início.

```json
{
  "version": 1,
  "devices": [
    {
      "id": "my-phone",
      "label": "Meu celular de teste",
      "good_for": "Um jogo que estou testando",
      "comment": "Valores só de exemplo; use os de um celular real.",
      "properties": {
        "ro.product.brand": "examplebrand",
        "ro.product.manufacturer": "ExampleBrand",
        "ro.product.model": "EX-1000 Pro",
        "ro.product.device": "ex1000",
        "ro.product.name": "ex1000_global",
        "ro.product.board": "exboard",
        "ro.soc.manufacturer": "ExampleChips",
        "ro.soc.model": "EC-9000"
      },
      "gpu_identity": { "name": "Example GPU 900" }
    }
  ]
}
```

- `id`: letras minúsculas, algarismos e hífens, até 32 caracteres. O id de um modelo embutido é recusado (um modelo embutido nunca é substituído) e, de dois modelos com o mesmo id, vale o primeiro.
- `label` e o `good_for`, que é opcional: uma linha de texto para todos os idiomas, ou um objeto com `pt-BR`, `en-US` e `es-ES`.
- `properties`: os cinco nomes `ro.product` são obrigatórios; `ro.product.board`, `ro.soc.manufacturer` e `ro.soc.model` são opcionais (sem eles ficam os da imagem). Nenhuma outra propriedade pode ser definida.
- Os valores vão para os arquivos de propriedades do Android, um `chave=valor` por linha, por isso cada um é conferido: só letras e algarismos sem acento, espaços e `_ - . ( ) +`, sem espaço no começo ou no fim, até 91 caracteres (o que o Android guarda), e nenhum espaço em `ro.product.device`, `.name` e `.board`. Quebra de linha, `=`, `#` ou `\` são recusados.
- `gpu_identity` leva só `name` (ASCII visível, até 255 caracteres). Sem ele, os jogos veem o nome da placa de vídeo do computador.
- São lidos até 32 modelos e 64 KiB.

Um modelo com erro é ignorado e nunca impede o Android de iniciar. O motivo aparece nos detalhes do início, embaixo da lista nas Configurações, em `rustemudroid profiles devices` e em `rustemudroid profiles check`. Sem um arquivo, `profiles check` confere o `devices.json` da pasta de dados junto com o `game-profiles.json`; com um `devices.json`, confere esse arquivo. Ele termina com código de saída 2 quando um modelo é ignorado. Alguns achados são só avisos, e o modelo é usado: uma chave que o cliente não conhece, a falta do `gpu_identity`, ou um fabricante de chip (`ro.soc.manufacturer`) que não vem com aquela família de placa de vídeo. Tire todos os valores de um mesmo celular real: os jogos comparam uns com os outros.

## Descobrir o nome do pacote de um jogo

- Na loja de aplicativos, o endereço da página do jogo termina com `?id=` seguido do nome do pacote.
- Com o jogo em primeiro plano: `adb shell dumpsys window | grep mCurrentFocus` mostra `pacote/atividade`.
- Pacotes instalados: `adb shell pm list packages | grep <parte do nome>`.

Use o pacote do próprio jogo, não o de um app que o abre ou atualiza.

## Testar um perfil no seu computador

1. Feche o cliente ou deixe-o aberto: o arquivo é lido toda vez que o Android inicia.
2. Crie ou edite o `game-profiles.json` ao lado do `launcher.json` na pasta de dados.
3. Confira:

   ```sh
   rustemudroid profiles check
   rustemudroid --state-dir <pasta de dados> profiles check
   rustemudroid profiles check caminho/para/game-profiles.json
   ```

   A conferência lê o arquivo como o cliente leria e mostra, por entrada, o que ela faria e se substitui uma entrada embutida. Ela lista as entradas ignoradas e as chaves que o cliente não conhece (uma chave escrita errado é ignorada pelo cliente) e termina com código de saída 2 quando há algum problema. Editores que leem JSON Schema podem validar o arquivo com o [`schema.json`](../src/game_profiles/schema.json).

4. Inicie o Android, abra o jogo e veja **Configurações → Jogos → Perfis de jogos** e os detalhes do início: eles mostram o perfil em uso e cada ajuste aplicado.
5. Para ajustes fixos no início, aceite a oferta de reinício. Em testes, `RUSTEMUDROID_GAME_PROFILES=accept` aceita sem perguntar.

```json
{
  "version": 1,
  "profiles": [
    {
      "package": "org.example.shooter",
      "card": "any",
      "why": "Só oferece a opção de 90 FPS em celulares que conhece; com o modelo de aparelho oferece e roda a 88 FPS a 120 Hz (v0.35.0).",
      "device": "phone-a",
      "refresh_rate": 120
    }
  ]
}
```

## Medir antes e depois

Uma entrada de perfil precisa de números do mesmo computador, da mesma imagem do Android e da mesma cena, com e sem ela.

- **Taxa de quadros.** Use o contador de quadros do próprio jogo quando ele tiver um. Senão, conte as novas apresentações da superfície do jogo pelo Android: **Configurações → Exibição → Contador de FPS → Superfície do jogo** mostra na janela, ou num terminal:

  ```sh
  adb shell dumpsys SurfaceFlinger --list | grep <pacote>
  adb shell dumpsys SurfaceFlinger --latency '<nome da camada da lista>'
  ```

  Cada linha do segundo comando é um quadro com o momento da apresentação em nanossegundos; o FPS é o número de quadros novos dividido pelo tempo entre o primeiro e o último. Meça janelas de 10 a 15 s, pelo menos três por braço, na mesma cena.
- **Ordem.** Alterne os braços (com, sem, sem, com) na mesma sessão. Um único início não prova nada; um computador ocupado baixa todos os números.
- **Anote** a versão do cliente, a imagem do Android, a placa de vídeo e a classe dela (integrada ou dedicada), a taxa da tela do Android, a versão do jogo e as opções gráficas dele.
- Para um jogo que não abre ou desenha errado, anote a mensagem ou um print antes e o resultado depois.

## Contribuir com um perfil para a tabela embutida

1. Abra uma issue **Game profile request** com a evidência, ou um pull request que altere o [`table.json`](../src/game_profiles/table.json).
2. Cada entrada precisa:
   - dizer o pacote e a classe de placa (`card`) em que foi medida (`any` só quando foi conferida nas duas classes, ou quando o problema não depende da placa);
   - ter um `why` com o sintoma antes, o resultado depois com FPS quando couber, e a versão do cliente da medição, como `(v0.35.0)`;
   - usar o menor ajuste que resolve o problema;
   - deixar `gpu_identity` e `device` de fora, a não ser que uma medição mostre que o jogo libera uma opção com eles.
3. Rode `cargo test --locked --release --features ui`. Os testes conferem o `table.json` e os exemplos desta página com o `schema.json` e com o leitor do cliente, e que toda entrada embutida tem um `why` com uma versão do cliente.
4. No pull request, preencha a seção **Game profile changes** do modelo.

Os modelos de aparelho seguem a mesma regra: poucas predefinições, cada uma com um motivo medido, e só valores técnicos no `devices.json`. Os nomes deles descrevem a classe do celular, nunca uma marca.
