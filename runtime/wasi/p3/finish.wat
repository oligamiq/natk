      (global.set $phase (i32.const 0))
      (if (global.get $cancelled)
        (then (call $task-cancel))
        (else
          (call $return (i32.ne (call $source-tag (local.get $err)) (i32.const {{OK}})))))
      (call $bp-dec)
      (i32.const 0)
