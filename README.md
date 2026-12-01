# Layout Checker (Android, em Rust)

App para conferir se a **geladeira de autosserviço do açougue** está abastecida conforme o
layout definido pela gerência para cada loja. Feito 100% em Rust, com interface em
[egui](https://github.com/emilk/egui). Funciona offline: tudo fica salvo no próprio celular.

## Como funciona

| Tela | O que faz |
|---|---|
| **Lojas** | Lista das lojas (01, 02, 03…) com o andamento da conferência. Botões **+ Nova loja** e **Importar PDF**. |
| **Conferência** | Cortes da loja **sem repetição**, agrupados por seção (Churrasco, Cortes Especiais, Aves…). Tocar num corte deixa ele **verde** (abastecido); sem marcação = ausente. Tem **pesquisa**, ordenação **A–Z**, **Z–A** e **Redefinir** (volta à ordem do layout), botão **Resetar** (nova conferência) e **Gerar texto**. |
| **Layout da loja** | Importar o PDF, cadastrar, **editar** e **excluir** cortes, renomear seções, alterar o número da loja ou excluí-la. Não permite nomes repetidos (ignora maiúsculas e acentos). |
| **Revisar importação** | Mostra o que foi lido do PDF antes de salvar; dá para corrigir nomes e remover itens. |

### Texto gerado

```
Loja 01:

Conferência do layout da geladeira de autosserviço do açougue:

Cortes ausentes:
- Picanha Bovino Peca Bandeja Kg
- Fraldinha Bovino Kg Bandeja Macilho
```

Botões **Copiar** (para colar no WhatsApp/e-mail) e **Compartilhar** (abre o menu do Android).

### Importação do PDF

O PDF do planograma (exportado do Excel) é lido assim:

1. O app encontra a grade pelas linhas da tabela e lê o texto de cada célula.
2. As linhas de título mescladas (ex.: "Auto Serviço Bovinos" → "Churrasco", "Cortes Tradicionais"…)
   viram as **seções**; cada coluna pertence à seção que está acima dela.
3. Os cortes são lidos da esquerda para a direita e de cima para baixo, **sem repetição**.
4. Fotos, riscos e anotações por cima da grade são ignorados.
5. O número da loja é sugerido a partir do nome do arquivo ou do título do PDF (ex.: `lj_1` → 01).

O PDF precisa ter texto (não pode ser uma foto ou um documento escaneado).

Na primeira importação o Android pede a permissão **"Acesso a todos os arquivos"**, necessária
para o app ler PDFs das pastas Download, Documentos e WhatsApp.

## Baixar o APK

A cada envio para a branch `main`, o GitHub Actions compila o app e publica o arquivo em
**Releases → "Layout Checker – última versão" → `layout-checker.apk`**.

Link direto: `https://github.com/fatosdesconstruidosbw-source/layout-checker/releases/download/ultima-versao/layout-checker.apk`

No celular, abra o link, baixe e instale (o Android vai pedir para permitir a instalação de
"fontes desconhecidas"). Funciona no Android 7.0 ou superior (ARM 64 e 32 bits).

### Atualizar sem precisar desinstalar (chave fixa)

Sem configuração, cada build é assinado com uma chave nova, então para instalar uma versão nova
é preciso desinstalar a anterior (e os dados cadastrados são apagados). Para usar sempre a mesma chave:

1. Gere uma chave (uma vez só, no seu PC, com Java instalado):
   ```
   keytool -genkeypair -keystore layoutchecker.keystore -alias layoutchecker -keyalg RSA -keysize 2048 -validity 10000
   ```
2. Converta para base64: `base64 -w0 layoutchecker.keystore` (Linux) ou
   `certutil -encode layoutchecker.keystore saida.txt` (Windows, sem as linhas BEGIN/END).
3. No GitHub: **Settings → Secrets and variables → Actions → New repository secret**:
   - `ANDROID_KEYSTORE_BASE64` = o texto base64
   - `ANDROID_KEYSTORE_PASSWORD` = a senha escolhida

Guarde o arquivo `.keystore` e a senha: sem eles não dá para publicar atualizações com a mesma assinatura.

## Estrutura

```
src/dados.rs         lojas, cortes, conferência, busca/ordem e texto exportado + testes
src/importar.rs      leitura do layout (grade, seções, sem repetição) + testes
src/leitor_pdf.rs    leitor do conteúdo do PDF (texto com posição e linhas da grade)
src/arquivos.rs      busca de PDFs nas pastas do celular
src/plataforma.rs    copiar, compartilhar e permissão de arquivos (JNI no Android)
src/ui.rs            telas e teclado na tela (egui)
src/lib.rs           ponto de entrada do Android (android_main)
examples/desktop.rs  roda o app no PC
examples/ler_pdf.rs  mostra no terminal o que é lido de um PDF
res/                 ícones do app
.github/workflows/   build automático do APK
```

## Desenvolvimento no PC

```
cargo test                                         # testes
LAYOUT_PDF_TESTE=layout.pdf cargo test             # inclui o teste com um PDF real
cargo run --example ler_pdf -- layout.pdf          # lista seções e cortes lidos do PDF
cargo run --example desktop                        # abre o app numa janela
```

O app usa um teclado próprio na tela, porque o teclado do Android não abre de forma confiável
em apps nativos. O botão "voltar" do Android fecha o teclado, o diálogo ou volta uma tela.
