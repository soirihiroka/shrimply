# Zed

La extensión de Zed (`editor/crates/ebi/editors/zed`) se conecta a `shrimply ebi lsp` mediante stdio.

## Instalación

Compila e instala la extensión desde la raíz del repositorio:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Instala la [CLI de Shrimply](../../editor/cli.md) o coloca el ejecutable independiente `ebi-lsp` en `PATH`; consulta [Servidor de lenguaje](language-server.md).

## Configuración

Para apuntar a un ejecutable personalizado o fijar un contexto de proyecto `.shrimplydb`, añade lo siguiente al archivo `settings.json` de Zed:

```json
{
  "languages": {
    "Ebi": {
      "language_servers": ["ebi-lsp"],
      "semantic_tokens": "full",
      "inlay_hints": { "enabled": true }
    }
  },
  "lsp": {
    "ebi-lsp": {
      "binary": {
        "path": "/absolute/path/to/shrimply",
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]
      }
    }
  }
}
```
