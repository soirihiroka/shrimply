# Final Cut Pro

O Shrimply importa e exporta XML do Final Cut Pro (`.fcpxml`), e também abre
pacotes `.fcpxmld` (selecione `Info.fcpxml` dentro do pacote se o seletor de
arquivos o abrir como uma pasta). No Final Cut Pro, ative a linha do tempo e
escolha **Arquivo → Exportar XML**. Para Final Cut Pro 7 XML legado (`.xml`,
raiz `xmeml`), consulte [Adobe Premiere Pro](premiere.md). Consulte
[Intercâmbio de linha do tempo](../interchange.md#media-handling) para saber
como caminhos de mídia, MKV e WebM são tratados.

Apenas as linhas **Suportado** e **Aproximado** são transferidas; todo o
restante é omitido.

| Recurso do Final Cut Pro | Importar | Exportar | Notas |
| --- | --- | --- | --- |
| Seleção de projeto | Aproximado | Suportado | A importação lê a primeira linha do tempo do projeto; a exportação grava a linha do tempo ativa do Shrimply. |
| Nome do projeto, tamanho da tela e taxa de quadros | Suportado | Suportado | Qualquer taxa de quadros racional é compatível em ambas as direções. |
| Storylines, clipes conectados, trilhas e lacunas | Suportado | Suportado | Storyline principal/secundárias, trilhas conectadas e lacunas alinham-se à grade de quadros. |
| Clipes de vídeo, imagem estática e áudio | Suportado | Suportado | Clipes baseados em arquivo preservam aparos, edições divididas, seleção de fluxo (`srcID`), estado ativado e caminhos de mídia locais. Na importação, proxies são usados como alternativa se a mídia original estiver ausente. |
| Clipes compostos, sincronizados, multicâmera e audições | Aproximado | Aproximado | Na importação, clipes compostos/sincronizados são achatados, clipes multicâmera usam o ângulo selecionado e audições usam o clipe ativo. Na exportação, sequências dobradas tornam-se itens `<ref-clip>` compostos de `<media>`. |
| Conformidade espacial, transformação e recorte | Aproximado | Aproximado | Escala, posição, âncora, rotação e aparo/recorte (`adjust-crop`) são transferidos com curvas `<keyframeAnimation>` em ambas as direções. |
| Opacidade e modos de mesclagem | Suportado | Suportado | Opacidade estática e com quadros-chave (`adjust-blend`) além de todos os modos de mesclagem padrão são transferidos em ambas as direções. |
| Retemporização (`timeMap`, `conform-rate`) | Aproximado | Aproximado | Velocidade constante, reverso e congelamento são transferidos nativamente; rampas de velocidade variável convertem-se em quadros-chave de velocidade em degraus na importação e pontos `<timeMap>` amostrados na exportação. |
| Transições (`<transition>`) | Aproximado | Aproximado | Transições de corte e fades de borda de vídeo são transferidos em storylines (`<spine>`); tipos de transição reconhecidos são mapeados pelo nome. |
| Volume de áudio, fades e pan | Aproximado | Aproximado | Volume estático e com quadros-chave em dB (`adjust-volume`), `fadeIn`/`fadeOut` e `adjust-panner` estático/com quadros-chave são transferidos em ambas as direções. |
| Filtros comuns de vídeo e áudio | Aproximado | Aproximado | Modificadores reconhecidos (desfoque, nitidez, vinheta, inverter, brilho/glow, chroma/luma key, ajustes/gradação de cor, LUT, espelho, pixelar, posterizar, limiar, relevo, detecção de bordas, distorção de lente, grão de filme, sombra projetada, equalizador, filtro passa-baixa/passa-alta, tom, compressor, limitador, noise gate, eco, chorus, tremolo, reverb, distorção, loudness) são transferidos como efeitos `<filter-video>` / `<filter-audio>` com parâmetros em quadros-chave. Efeitos não reconhecidos e modelos do Motion são omitidos. |
| Geradores de cor sólida, barras e ruído | Aproximado | Aproximado | Cor Sólida, Barras de Cor SMPTE / Padrão de Teste e Ruído Branco são transferidos como clipes geradores `<video>`. |
| Títulos | Aproximado | Aproximado | Texto editável, família da fonte, tamanho, cor, negrito/itálico, alinhamento e ajustes visuais são transferidos via `<title>`. |
| Legendas | Aproximado | Aproximado | Faixas de legendas são transferidas como elementos `<caption>` com temporização, texto e função de idioma. |
| Marcadores e marcadores de capítulo | Aproximado | Aproximado | Marcadores de clipe são anexados aos clipes; comentários da linha do tempo são transferidos como elementos `<marker>` da spine. |
