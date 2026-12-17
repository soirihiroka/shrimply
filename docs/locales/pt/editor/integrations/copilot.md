# GitHub Copilot

O Shrimply pode exibir sugestões em linha do GitHub Copilot ao editar
[expressões de propriedades](../../ebi/expressions.md) e arquivos `.ebi` na aba
**Código-fonte** do inspetor de clipe. Selecione **Pré-visualização** para ver a
animação e **Código-fonte** para voltar ao código.

## Configuração

1. Abra **Configurações → Integrações → GitHub Copilot**.
2. Se você vir **Instalar**, escolha essa opção para baixar o
   [servidor de linguagem do GitHub Copilot](https://github.com/github/copilot-language-server-release#readme)
   autônomo pelo npm. O Shrimply verifica o download e o instala para a sua conta
   de usuário. Você pode pular esta etapa se o Shrimply já encontrar
   `copilot-language-server` no seu `PATH`.
3. Escolha **Entrar** e insira o código do dispositivo exibido no Shrimply na
   página do GitHub que abrir.

O instalador oferece suporte a Linux, macOS e Windows em x64 e ARM64.
Ele funciona sem Node.js, npm ou Bun instalados.

O Shrimply restaura automaticamente um login salvo em inicializações posteriores.

## Sugestões em linha

Use a alternância **Sugestões em linha** em **GitHub Copilot** para ativar
ou desativar as sugestões enquanto permanece conectado. Quando ativado, o Shrimply compartilha
a expressão ativa e o texto de referência relevante do Ebi, ou o código-fonte do arquivo Ebi
ativo, com o GitHub Copilot.

As sugestões aparecem no final de uma linha:

- <kbd>Tab</kbd>: aceitar sugestão
- <kbd>Esc</kbd>: descartar sugestão
- <kbd>Ctrl+Shift+Space</kbd>: solicitar uma sugestão manualmente
