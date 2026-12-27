      (local $count i32) (local $requested i64)
      (loop $again
        (if (local.get $event) (then
          (local.set $count (i32.shr_u (local.get $copy) (i32.const 4)))
          (global.set $sent (i32.add (global.get $sent) (local.get $count)))
          (if (i32.or (i32.ne (i32.and (local.get $copy) (i32.const 15)) (i32.const 0))
             (i32.eqz (local.get $count)))
             (then
               (if (i64.ne (call $policy (i64.extend_i32_u (global.get $sent)) (i64.const {{LEN}})) (i64.const 0))
                 (then (global.set $failed (i32.const 1))))
               (return (call $start-future))))))
        (local.set $requested (call $policy (i64.extend_i32_u (global.get $sent)) (i64.const {{LEN}})))
        (if (i64.eqz (local.get $requested)) (then (return (call $start-future))))
        (if (i64.gt_u (local.get $requested) (i64.extend_i32_u (i32.sub (i32.const {{LEN}}) (global.get $sent))))
          (then (global.set $failed (i32.const 1)) (return (call $start-future))))
        (local.set $copy (call $write (global.get $stream) (global.get $sent) (i32.wrap_i64 (local.get $requested))))
        (if (i32.eq (local.get $copy) (i32.const -1))
          (then (return (call $wait (global.get $stream)))))
        (local.set $event (i32.const 1))
        (br $again))
      unreachable
