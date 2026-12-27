      (local $count i32) (local $requested i64)
      (loop $again
        (if (local.get $event) (then
          (local.set $count (i32.shr_u (local.get $copy) (i32.const 4)))
          (local.set $sent-local (i32.add (local.get $sent-local) (local.get $count)))
          (if (i32.or (i32.ne (i32.and (local.get $copy) (i32.const 15)) (i32.const 0))
             (i32.eqz (local.get $count)))
             (then
               (if (i64.ne (call $policy (i64.extend_i32_u (local.get $sent-local)) (i64.const {{LEN}})) (i64.const 0))
                 (then (local.set $failed-local (i32.const 1))))
               (return (call $start-future (local.get $stream-h) (local.get $future-h) (local.get $failed-local) (local.get $descriptor) (i32.const 0)))))))
        (local.set $requested (call $policy (i64.extend_i32_u (local.get $sent-local)) (i64.const {{LEN}})))
        (if (i64.eqz (local.get $requested)) (then (return (call $start-future (local.get $stream-h) (local.get $future-h) (local.get $failed-local) (local.get $descriptor) (i32.const 0)))))
        (if (i64.gt_u (local.get $requested) (i64.extend_i32_u (i32.sub (i32.const {{LEN}}) (local.get $sent-local))))
          (then (local.set $failed-local (i32.const 1)) (return (call $start-future (local.get $stream-h) (local.get $future-h) (local.get $failed-local) (local.get $descriptor) (i32.const 0)))))
        (local.set $copy (call $write (local.get $stream-h) (local.get $sent-local) (i32.wrap_i64 (local.get $requested))))
        (if (i32.eq (local.get $copy) (i32.const -1))
          (then (return (call $save-stream (local.get $stream-h) (local.get $future-h) (local.get $sent-local) (local.get $descriptor)))))
        (local.set $event (i32.const 1))
        (br $again))
      unreachable
