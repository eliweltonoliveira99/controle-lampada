# Lâmpada do quarto

Aplicativo em Rust para controlar a lâmpada Ekaza T710C pela rede local no Windows x64. Permite ajustar cor, brilho e temperatura do branco.

Para gerar o aplicativo a partir deste repositório, execute `distribuir.cmd` com as ferramentas de compilação descritas abaixo. Abra `dist/controle-lampada.exe` com dois cliques. Consulte o [guia rápido](assets/LEIA-ME.txt) para configurar o perfil protegido do Windows.

O diretório `vendor/eframe` contém o eframe 0.33.3 com uma alteração em `src/native/run.rs` para aguardar eventos do Windows enquanto a janela está na bandeja. Mantenha essa pasta ao compilar.

## Uso

- Abrir o programa de novo, com ou sem `--gui`, traz de volta a janela da mesma conta e sessão do Windows. Os comandos de terminal continuam independentes.
- **Minimizar** oculta a janela na bandeja. Clique no ícone para reabrir. O **X** oferece **Encerrar**, **Manter na bandeja** e **Cancelar**. No menu do ícone, **Sair** encerra diretamente.
- **Ligar** e **Desligar** atuam imediatamente. O painel exibe o último estado confirmado e a idade da leitura.
- Em **Branca**, selecione **Branco quente** ou **Branco frio** e clique em **Aplicar luz branca**. Mudar só o tom conserva o brilho branco. Para alterá-lo na mesma operação, ajuste a barra de 1% a 100% ou escolha um dos quatro atalhos antes de aplicar.
- Em **Cor**, selecione uma amostra ou ajuste matiz, saturação e brilho. Clique em **Aplicar cor**. O brilho colorido é independente do brilho branco.
- A ilustração mostra uma prévia durante a edição. O ponto na aba indica uma alteração pendente. **Descartar prévia** ou **Esc** desfaz a edição da aba atual. As setas esquerda e direita ajustam uma barra em foco.
- **F5** ou a seta circular atualiza a leitura. Enquanto a janela está em foco, o painel consulta a lâmpada a cada 45 segundos, sem sobrescrever edições. Se a consulta falhar, o painel identifica a leitura anterior e suspende novas escritas até **Reconectar**.

## Perfil protegido

O aplicativo procura `%LOCALAPPDATA%\ControleLampada\perfil.dpapi`. O arquivo contém o perfil inteiro protegido com a DPAPI do Windows no escopo do usuário. A gravação usa um arquivo temporário já protegido e substitui o perfil anterior após escrever e sincronizar os dados. O ID e a chave salvos não aparecem na janela nem nos erros.

No primeiro uso em outra conta, ou para refazer o cadastro pela engrenagem, siga estes passos.

1. Conecte o computador à rede local da lâmpada. Mantenha a lâmpada alimentada.
2. Clique em **Importar devices.json** e selecione um cadastro TinyTuya de um único dispositivo. Como alternativa, informe o ID e a chave local de 16 bytes nos campos mascarados.
3. Se necessário, escolha **Obter IP e versão de snapshot.json**. O aplicativo aceita apenas uma correspondência exata do ID e mantém a chave do cadastro. Também é possível preencher o IP local e escolher a versão, de 3.1 a 3.5. A versão padrão é 3.3.
4. Clique em **Testar e salvar**. A GUI consulta o estado e só substitui o perfil se a lâmpada responder. Use a seta de voltar para cancelar a alteração.

O aplicativo não procura credenciais na pasta do executável nem na pasta de trabalho. Ele lê os JSONs somente na importação explícita, com limite de 4 MiB por arquivo. A proteção do perfil não altera os JSONs de origem. Mantenha esses arquivos privados e compartilhe apenas o conteúdo de `dist`. A proteção da conta não impede programas executados como o mesmo usuário de acessar o perfil.

## Controle local Tuya

| DP | Função | Tratamento |
| --- | --- | --- |
| 20 | Energia | Booleano. Só os comandos de energia escrevem esse DP. |
| 21 | Modo | `white` ao aplicar branco e `colour` ao aplicar HSV. Cena e música são reconhecidas na leitura. |
| 22 | Brilho branco | Inteiro de 10 a 1000. A troca isolada de temperatura omite este DP. |
| 23 | Temperatura | `temp_value_v2` de 0 a 1000. Os atalhos usam 0 para quente e 1000 para frio. Valores intermediários são preservados ao ajustar só o brilho. |
| 24 | Cor HSV | Doze dígitos hexadecimais, quatro por componente. H de 0 a 359°, S e V de 0 a 1000. O brilho da cor é V. |

O mapeamento segue o cadastro da lâmpada e as [definições de iluminação da Tuya](https://developer.tuya.com/en/docs/iot/product-function-definition?id=K9s9rhj576ypf). A [descrição original do DP23](https://developer.tuya.com/cn/docs/iot/product-function-definition?id=K9s9rhj576ypf) indica a ordem do branco mais quente ao mais frio. A aparência da prévia é aproximada.

Uma thread de trabalho executa a leitura do perfil, os diálogos de importação e as operações de rede usando um runtime Tokio. A GUI aceita uma solicitação por vez. Cada solicitação tem uma nova conexão, com até 5 s para conectar, 6 s para confirmar e 1 s para encerrar. A aplicação combina respostas parciais em `dps` e `data.dps` da operação atual. Só confirma comandos quando recebe a energia, o modo pertinente e os valores solicitados. Não há repetição automática de escrita.

### Diagnóstico

- **Sem conexão** — confira energia, rede, IP e outros controladores locais. Se o endereço mudou, atualize-o na engrenagem.
- **Sem confirmação** — consulte o estado antes de repetir a ação. Confira a chave e a versão do protocolo. Um novo pareamento pode exigir nova importação.
- **Perfil indisponível** — abra o programa na conta que salvou o perfil ou refaça a importação.
- **Janela não abre** — confira o driver gráfico e o suporte a OpenGL.

## Desenvolvimento e distribuição

Para recompilar no Windows x64, use Rust estável com MSVC, as ferramentas C++ do Visual Studio e o Windows SDK. Execute `distribuir.cmd` na raiz. Ele compila em release com o lockfile e copia somente o executável e as instruções para `dist`. O aplicativo inclui o ícone e usa o runtime C estático no alvo x64 MSVC. Feche o executável antes de substituí-lo.

```text
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --release
distribuir.cmd
```

Os testes usam dados sintéticos, sem acesso à lâmpada. A suíte cobre confirmação parcial, DP23, controles egui, leitura de JSON, validação do perfil e proteção DPAPI no Windows.

Para testar a instância única, a bandeja e o diálogo de fechamento, execute `cargo test --locked --test tray -- --ignored --nocapture` em uma sessão interativa com o Explorer e sem outra instância desta versão aberta. O teste inicia processos sem acesso ao perfil e interage apenas com as janelas dos filhos.

### Terminal opcional

`--gui` abre a janela. `on`, `off` e `status` imprimem `on` ou `off` após confirmação. Para aguardar a saída de um binário gráfico no PowerShell, use por exemplo `./dist/controle-lampada.exe status | Out-Host`. A saída de erro é genérica. O código de saída é 0 para sucesso, 1 para falha e 2 para argumentos inválidos.

O comando `importar <devices.json> [snapshot.json]` serve para provisionar uma conta sem perfil. Ele valida e protege os dados sem acessar a rede e recusa substituir um perfil existente. A GUI permite testar e substituir o perfil.

Na CLI, `DEVICE_ID`, `LOCAL_KEY` e `IP` juntos têm prioridade sobre o perfil. Um conjunto parcial resulta em erro. Com o conjunto completo também estão disponíveis `TUYA_VERSION`, `TUYA_DP`, `TUYA_DP_MODE`, `TUYA_DP_BRIGHTNESS`, `TUYA_DP_TEMPERATURE` e `TUYA_DP_COLOR`. Os DPs precisam ser distintos. Apenas o de modo admite zero para desativar a troca. Evite gravar credenciais em scripts, histórico ou repositórios.
