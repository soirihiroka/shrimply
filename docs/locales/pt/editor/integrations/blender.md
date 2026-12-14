# Blender

No desktop, o Shrimply usa uma cópia instalada localmente do Blender para ler e
renderizar arquivos `.blend`. No macOS, o executável padrão é
`/Applications/Blender.app/Contents/MacOS/Blender`. Para usar outra instalação
ou configurar o Blender em outras plataformas, abra o menu do aplicativo e escolha
Configurações → Integrações. Em **Blender**, clique em **Escolher…** e selecione o executável do Blender. O Shrimply verifica o
executável selecionado e o memoriza para projetos futuros.

O Blender lê os metadados do arquivo diretamente, incluindo arquivos `.blend` compactados.
A instalação do Blender configurada deve oferecer suporte à versão do arquivo. A importação
relata um erro se o Blender não conseguir abrir o arquivo.

Após selecionar o Blender, importe um arquivo `.blend` em uma faixa de vídeo com
Adicionar → Importar mídia… ou arraste-o para a linha do tempo. Selecione o
item para escolher sua cena, camada de visualização, câmera e configurações de pré-visualização no
inspetor.

Fontes do Blender exigem aprovação antes da inspeção de metadados ou renderização.
Consulte [Confiança da fonte](../integrations.md#source-trust) para as configurações de confiança de arquivos e pastas.
