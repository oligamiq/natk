      (if (i32.or (local.get $err) (global.get $cancelled))
        (then (call $desc-drop (global.get $fd)) (return (call $terminal (i32.const 1)))))
      (global.set $phase (i32.const 4))
      (call $start-subtask (call $file-sync (global.get $fd) (i32.const 176)))
