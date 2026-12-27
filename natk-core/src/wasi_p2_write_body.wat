      (local $sent i32) (local $count i32) (local $permit i64) (local $p i32) (local $waited i32)
      (block $done
        (loop $again
          (br_if $done (i32.eq (local.get $sent) (i32.const {{LEN}})))
          (call $check (local.get $out) (i32.const 16))
          (if (call $failed-check) (then (return (i32.const 1))))
          (local.set $permit (i64.load (i32.const 24)))
          (if (i64.eqz (local.get $permit))
            (then
              ;; A ready pollable should guarantee a positive permit or
              ;; typed error. If violated, settle pending writes and fail
              ;; rather than spin on repeated false-ready notifications.
              (if (local.get $waited)
                (then
                  (call $flush (local.get $out) (i32.const 16))
                  (drop (call $failed-unit))
                  (return (i32.const 1))))
              (local.set $p (call $subscribe (local.get $out)))
              (call $block (local.get $p))
              (call $poll-drop (local.get $p))
              (local.set $waited (i32.const 1))
              (br $again)))
          (local.set $count (i32.sub (i32.const {{LEN}}) (local.get $sent)))
          (if (i64.lt_u (local.get $permit) (i64.extend_i32_u (local.get $count)))
            (then (local.set $count (i32.wrap_i64 (local.get $permit)))))
          (call $write (local.get $out) (local.get $sent) (local.get $count) (i32.const 16))
          (if (call $failed-unit) (then (return (i32.const 1))))
          (local.set $sent (i32.add (local.get $sent) (local.get $count)))
          (local.set $waited (i32.const 0))
          (br $again)))
      (call $flush (local.get $out) (i32.const 16))
      (call $failed-unit)
