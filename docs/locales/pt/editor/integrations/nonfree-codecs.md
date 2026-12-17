# Codecs não livres

Compilações para desktop no Linux, macOS e Windows podem decodificar gravações
locais RED R3D (`.r3d`) e Blackmagic RAW (`.braw`) por meio de um processo de
worker isolado, sem embutir SDKs proprietários de fornecedores no binário
principal do editor.

## Configuração por formato

| Formato | Disponibilidade | Configuração |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak Linux x86-64, aplicativo macOS Apple Silicon, compilação Windows x86-64 | Abra **Configurações → Integrações → Codecs não livres**, revise o contrato de licença do fornecedor, baixe o adaptador e as bibliotecas de tempo de execução e ative a decodificação para novos clipes. |
| Blackmagic RAW (`.braw`) e compilações personalizadas | Compilação a partir do código-fonte | Compile o worker e os adaptadores dos fornecedores com os SDKs dos fornecedores e aponte `SHRIMPLY_BRAW_WORKER` ou `SHRIMPLY_RED_WORKER` para o executável do worker. Consulte [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) para obter versões de SDK e flags de compilação. |

Para obter os termos de licença dos SDKs de fornecedores e do tempo de execução,
consulte [Licenças](../../licenses.md#nonfree-sdk-and-codec-terms).
