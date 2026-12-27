;; WASI snapshot preview1, one explicit stdout command.
;; Read-only source bytes at 0..16; ciovec 16..24, nwritten 24..28.
;; subscription 32..80, event 80..112, nevents 112..116.
;; No guest stack or allocator; all remaining state is scalar locals.
(module
  (import "wasi_snapshot_preview1" "fd_write"
    (func $write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "poll_oneoff"
    (func $poll (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  {{P1_FILE_IMPORTS}}
  (memory (export "memory") 1 1)
  (data (i32.const 0) "{{DATA}}")
  {{P1_FILE_DATA}}
  (func $wait-write (param $fd i32) (result i32)
    ;; Subscription userdata=1, type=fd_write(2), descriptor=stdout(1).
    (i64.store (i32.const 32) (i64.const 1))
    (i32.store8 (i32.const 40) (i32.const 2))
    (i32.store (i32.const 48) (local.get $fd))
    (i32.store (i32.const 112) (i32.const 0))
    (if (call $poll (i32.const 32) (i32.const 80) (i32.const 1) (i32.const 112))
      (then (return (i32.const 1))))
    (i32.or
      (i32.or
        (i32.ne (i32.load (i32.const 112)) (i32.const 1))
        (i64.ne (i64.load (i32.const 80)) (i64.const 1)))
      (i32.or
        (i32.ne (i32.load16_u (i32.const 88)) (i32.const 0))
        (i32.ne (i32.load8_u (i32.const 90)) (i32.const 2)))))
  {{POLICY}}
  (func $write-all (param $fd i32) (result i32)
    (local $sent i32) (local $errno i32) (local $count i32) (local $retried i32) {{P1_LOCALS}}
    (block $done
      (loop $again
        {{P1_NEXT}}
        (i32.store (i32.const 16) (local.get $sent))
        (i32.store (i32.const 20) {{P1_COUNT}})
        (i32.store (i32.const 24) (i32.const 0))
        (local.set $errno (call $write (local.get $fd) (i32.const 16) (i32.const 1) (i32.const 24)))
        (if (i32.eq (local.get $errno) (i32.const 6))
          (then
            ;; A nonblocking AGAIN gets one real readiness wait. If the
            ;; subsequent write still cannot progress, report failure rather
            ;; than spin on repeated immediate readiness notifications.
            (if (local.get $retried) (then (return (i32.const 1))))
            (if (call $wait-write (local.get $fd)) (then (return (i32.const 1))))
            (local.set $retried (i32.const 1))
            (br $again)))
        (if (local.get $errno) (then (return (i32.const 1))))
        (local.set $count (i32.load (i32.const 24)))
        (if (i32.or (i32.eqz (local.get $count))
                (i32.gt_u (local.get $count) {{P1_COUNT}}))
          (then (return (i32.const 1))))
        (local.set $sent (i32.add (local.get $sent) (local.get $count)))
        (local.set $retried (i32.const 0))
        (br $again)))
    (i32.const 0))
  (func $source-tag (param $failed i32) (result i32)
    (if (result i32) (local.get $failed) (then (i32.const {{ERR}})) (else (i32.const {{OK}}))))
  (func (export "_start")
    {{P1_ENTRY}}
    (if (i32.ne (call $source-tag {{P1_RESULT}}) (i32.const {{OK}}))
      (then (call $exit (i32.const 1)) unreachable))))
