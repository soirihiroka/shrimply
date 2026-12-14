# Como funciona

O `shrimply-project-server` hospeda projetos compartilhados do Shrimply, histórico de revisões, mídia endereçada por conteúdo e sessões de captura ao vivo via gRPC sobre HTTP/2 (protocolo 6, porta padrão `27486`).

- **`GET /v1`** informa a versão do protocolo, a versão da compilação, a revisão Git e o nome do servidor para verificações de compatibilidade antes do login.
- **Descoberta em rede local** anuncia `_shrimply._tcp.local.` via DNS-SD em endereços que não sejam loopback, a menos que `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- **Armazenamento** mantém metadados, revisões e arquivos de texto incorporados em um único banco de dados SQLite, e mídia binária deduplicada em `<database>.blobs/<sha256>` (envios retomáveis em partes, leituras por intervalo de bytes, picos de forma de onda compartilhados). **Limpar cache** remove a mídia local baixada e os ativos do Ebi.

## Projetos compartilhados

Selecione seu [servidor de projetos](install.md) em **Local** ao criar um projeto ou abra um projeto compartilhado existente a partir do iniciador. Os colaboradores mantêm cursores de reprodução e seleções independentes; edições sem sobreposição são mescladas na revisão mais recente, enquanto edições ativas exigem conexão com o servidor.

Use **Salvar como** para exportar um arquivo `.shrimp` local e a pasta `.media` adjacente (mova ambos juntos). Renderize fontes do Blender e do Manim para mídia antes de importá-las em um projeto compartilhado. O servidor também retransmite fluxos de captura ao vivo compartilhados e gravações remotas entre hosts conectados sob demanda.

## Histórico de versões

Cada edição publicada cria uma revisão. Atualize o Shrimply e o servidor de projetos juntos. Enderece um projeto compartilhado na CLI com `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Remova `--dry-run` para publicar a revisão restaurada como um novo head (`--expected-head` rejeita a restauração se edições mais recentes tiverem chegado).

## Arquivos de texto do projeto

Os projetos podem incorporar scripts e dados de texto em caminhos que diferenciam maiúsculas de minúsculas (até 512 arquivos, 256 KiB cada, 2 MiB no total). Verificações de resumo criptográfico impedem que gravações desatualizadas sobrescrevam edições simultâneas:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Scripts do Ebi incorporados resolvem importações relativas dentro da árvore de arquivos do projeto; ativos HTTP remotos buscados por um script do Ebi compartilhado são fixados no servidor para todos os colaboradores.
