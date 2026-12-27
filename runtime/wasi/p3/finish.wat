      (if (local.get $cancelled-local)
        (then (global.set $cancelled (i32.const 0)) (call $task-cancel))
        (else
          (call $return (i32.ne (call $source-tag (local.get $err)) (i32.const {{OK}})))))
      (call $bp-dec)
      (i32.const 0)
