local cmd = { 'ebi-lsp' }
for _, candidate in ipairs({
  'shrimply',
  'shrimply-dev',
  vim.fn.expand('~/.local/bin/shrimply'),
  vim.fn.expand('~/Applications/Shrimply.app/Contents/MacOS/shrimply'),
  '/Applications/Shrimply.app/Contents/MacOS/shrimply',
}) do
  local path = vim.fn.exepath(candidate)
  if path ~= '' then
    cmd = { path, 'ebi', 'lsp' }
    break
  end
end

return {
  cmd = cmd,
  filetypes = { 'ebi' },
  root_markers = { '.git' },
}
