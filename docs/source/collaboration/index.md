# Shared Projects

Choose your [project server](install.md) under **Location** when creating a
project. Open existing shared projects from that server in the launcher. Each
editor keeps their own playhead and selection.

## Work offline

Shared projects keep a local draft and synchronize on reconnect. Independent
changes merge. Conflicting changes stay available in a recovery checkpoint.
Use **Save As** to make a local project copy with its media and project text
files. Render Blender and Manim sources to media before importing them into a
shared project.

## Version history

The server keeps a revision for each published project edit, including changes
to its text files. History starts at the current revision when you upgrade an
existing server. Upgrade Shrimply and the project server together. Use the
registered local workspace as the CLI project target.

```sh
shrimply --project film.shrimp project history list
shrimply --project film.shrimp project history diff --from 8 --to 12
shrimply --project film.shrimp project history name --revision 12 --name 'Review cut'
shrimply --project film.shrimp --dry-run project history restore --revision 8 --expected-head 12
```

Run the restore without `--dry-run` to publish the selected contents as a new
revision. Synchronize your pending edits first. The expected head protects edits
that arrive while you review the old version.

## Project text files

Store scripts, configuration, and text data under case-sensitive paths such as
`scenes/title.ebi`. A project supports up to 512 files, 256 KiB per file, and
2 MiB of text in total. Use the digest returned by a read to replace, move, or
remove a file. Different collaborators can edit files, edit the timeline, and
record at the same time. A file edit based on stale contents goes to recovery
if it conflicts during sync.

```sh
shrimply --project film.shrimp project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project film.shrimp ebi check-file --path scenes/title.ebi
shrimply --project film.shrimp ebi insert --path scenes/title.ebi --frame 0
shrimply --project film.shrimp project files read --path scenes/title.ebi
```

Project-owned Ebi resolves relative imports and text data within the embedded
tree. Store binary media through the regular project media workflow. Use
`shrimply schema edit apply` to discover how to save files and attach a scene
in one edit.
