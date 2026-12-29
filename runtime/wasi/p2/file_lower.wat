
(alias core export $memory-instance "realloc" (core func $realloc))
(core func $dirs-lower (canon lower (func $dirs) (memory $mem) (realloc $realloc) string-encoding=utf8))
(core func $file-open-lower (canon lower (func $file-open) (memory $mem) string-encoding=utf8))
(core func $file-stream-lower (canon lower (func $file-stream) (memory $mem)))
(core func $file-sync-lower (canon lower (func $file-sync) (memory $mem)))
(core func $desc-drop (canon resource.drop $desc))