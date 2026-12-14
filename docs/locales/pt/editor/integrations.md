# Integrações

O Shrimply se integra a aplicativos externos, codecs e ferramentas de
desenvolvimento configurados em **Configurações → Integrações**:

- **[Blender](integrations/blender.md)** — renderize cenas `.blend` diretamente na linha do tempo.
- **[Manim](integrations/manim.md)** — execute cenas Python do ManimGL e exponha parâmetros no inspetor.
- **[Codecs não livres](integrations/nonfree-codecs.md)** — decodifique clipes Blackmagic RAW (`.braw`) e RED (`.r3d`).
- **[GitHub Copilot](integrations/copilot.md)** — sugestões inline para expressões de propriedade e arquivos Ebi independentes na aba Código.
- **[CLI](cli.md)** — instale os comandos `shrimply` e `ebi` no seu `PATH`.

## Confiança na origem

Arquivos do Blender e do Manim podem executar código arbitrário com a sua
conta de usuário. O Shrimply solicita confirmação antes de inspecionar ou
renderizar um arquivo que você ainda não aprovou. As opções são **Cancelar**,
**Confiar em N arquivos** e **Confiar em N pastas**.

- **Confiar em N arquivos** cobre edições posteriores nesses caminhos exatos.
- **Confiar em N pastas** cobre tudo dentro dessas pastas, incluindo novos arquivos.

As aprovações são armazenadas em **Configurações → Fontes confiáveis**, e não no
arquivo do projeto. Mover um arquivo para fora de um caminho confiável aciona a
confirmação novamente.

A confiança se estende a tudo o que esse arquivo importar ou executar — isto não
é um sandbox. Aprove apenas arquivos que você controla ou cujos autores você
confia.

Cenas do [Ebi](../ebi/quickstart.md) (`.ebi`) são executadas dentro do
compilador limitado do Ebi e não executam programas externos arbitrários.
