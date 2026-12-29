
(import "" "dirs" (func $dirs (param i32)))
(import "" "file-open" (func $file-open (param i32 i32) (result i32)))
(import "" "file-sync" (func $file-sync (param i32 i32) (result i32)))
(import "" "desc-drop" (func $desc-drop (param i32)))
(import "" "subtask-drop" (func $subtask-drop (param i32)))