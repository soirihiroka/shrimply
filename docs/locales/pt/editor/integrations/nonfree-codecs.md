# Codecs não livres

Compilações para Linux, macOS e Windows podem abrir clipes locais RED R3D (`.r3d`) e
Blackmagic RAW (`.braw`) por meio de um processo de worker de codec isolado e um
adaptador do fornecedor correspondente. O editor mantém seu caminho padrão do FFmpeg e é compilado
sem os SDKs dos fornecedores.

## RED R3D e Blackmagic RAW

| Formato | Disponibilidade | Configuração |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak Linux x86-64, aplicativo macOS Apple Silicon, ZIP Windows x86-64 | Vem com o binário do worker. Abra **Configurações → Integrações → Codecs não livres** para revisar o contrato de usuário final e baixar o adaptador e as bibliotecas de tempo de execução e, em seguida, ative ou desative a decodificação para novos clipes. |
| Blackmagic RAW (`.braw`) e compilações personalizadas | Compilação a partir do código-fonte | Compile o worker e os adaptadores dos fornecedores com os SDKs dos fornecedores e, em seguida, aponte `SHRIMPLY_BRAW_WORKER` ou `SHRIMPLY_RED_WORKER` para o executável do worker. Consulte [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) para obter flags de compilação, versões de SDK e detalhes de empacotamento. |

## Transporte de quadros

Cada clipe RAW aberto é executado em seu próprio processo de worker. Quadros de CPU RGB48 decodificados são
transferidos por meio de memória compartilhada usando amostras iceoryx2 emprestadas sem cópias
extras. No Linux, com o adaptador CUDA opcional e um renderizador NVIDIA
compatível, clipes RED podem descompactar e fazer debayer diretamente na GPU via CUDA IPC
e transferir para o Vulkan.

Para obter os termos de licença dos SDKs de fornecedores e do tempo de execução, consulte
[Licenças](../../licenses.md#nonfree-sdk-and-codec-terms).
