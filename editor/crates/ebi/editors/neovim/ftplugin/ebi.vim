if exists('b:did_ftplugin')
  finish
endif
let b:did_ftplugin = 1

setlocal comments=:# commentstring=#\ %s
setlocal autoindent expandtab shiftwidth=4 softtabstop=-1

let b:undo_ftplugin = 'setlocal comments< commentstring< autoindent< expandtab< shiftwidth< softtabstop<'
