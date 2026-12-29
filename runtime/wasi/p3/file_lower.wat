
(alias core export $memory-instance "realloc" (core func $realloc))
(core func $dirs-lower (canon lower (func $dirs) (memory $mem) (realloc $realloc) string-encoding=utf8))
(core func $open-lower (canon lower (func $file-open) (memory $mem) (realloc $realloc) string-encoding=utf8 async))
(core func $sync-lower (canon lower (func $file-sync) (memory $mem) (realloc $realloc) string-encoding=utf8 async))
(core func $desc-drop (canon resource.drop $desc))
(core func $subtask-drop (canon subtask.drop))