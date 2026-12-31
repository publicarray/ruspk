# spkrepo vs ruspk Benchmark

December 2026: ruspk and spkrepo 0.9.7 with SynoCommunity's data (204 packages,
6,270 builds, 518,557 download statistics), on a laptop with an AMD Ryzen 7 7840U
(16 threads) and PostgreSQL 18. `wrk`, the servers and PostgreSQL share the CPU.

* spkrepo has 16 gunicorn workers and its default cache, Redis. With fewer workers
  it needs far less memory than shown here.
* ruspk has its own cache in memory, which is not shared between several servers.
* `Connection: Close` as in the older tests.

### Realistic mix of devices

100 clients ask for 4,404 different lists: 436 combinations of architecture and DSM
version, as often as in the download statistics of the last 90 days. Languages are
not in the statistics, so half of the requests are assumed to be English and the
rest a mix. The caches start empty.

|Req/sec|0 to 10 s|10 to 20 s|20 to 30 s|Median response at the end|Memory|
|-|-|-|-|-|-|
|spkrepo, Redis cache|538|1,069|1,431|66 ms|2.1 GB, Redis 312 MB|
|ruspk|9,099|16,416|18,019|4.2 ms|288 MB|
|ruspk, clients accept gzip|18,435|69,740|81,712|0.5 ms|279 MB|
|ruspk before (`62a4e02`)|1,911|1,843|1,830|82 ms|234 MB|

One round, except for the last row (means of 2). ruspk used to keep at most 128 MB
of uncompressed lists and forgot all of them when it was full. Now it compresses
them, removes only the oldest, and keeps 256 MB (`CACHE_SIZE_MB`).

Run it with `server/tests/compat/bench.sh mix` after `up.sh DUMP`.

### One list

Every request asks for the list for `geminilake` on DSM 7.2, with 169 packages.

||spkrepo|ruspk||
|-|-|-|-|
|No cache, 100 clients|106 Req/sec|**466** Req/sec|4.4x|
|With cache, 100 clients|2,053 Req/sec|**18,633** Req/sec|9x|
|No cache, 1 client|60 ms|**13 ms**|4.4x|
|With cache, 1 client|2.6 ms|**0.39 ms**|6.7x|

Clients here do not accept gzip, so ruspk decompresses the list for each of them.
Before the cache was compressed it reached 42,064 Req/sec and 0.13 ms.

Run it with `server/tests/compat/bench.sh`.

## Older results

These used older versions, data and hardware, so do not compare them with the
numbers above.

* same database
* Not an entirely fair benchmark when it come to caching
  * spkrepo is using disk cache and ruspk is using memory
* `Connection: Close` because keep-alive requests are unrealistic as a benchmark for the real world.
* ruspk out performs spkrepo by a huge margin

||spkrepo|ruspk|
|-|-|-|
|No Cache|16 Req/sec|**371** Req/sec|
|With build in Memory Cache||**62,514** Req/sec|
|With File Cache|3,231 Req/sec||
|With Redis Cache|2,779 Req/sec||

To run this test on your own, my spkrepo [config-bench.py](https://github.com/publicarray/spkrepo/blob/benchmark/spkrepo/config-bench.py)

```sh
## spkrepo wsgi NO Cache
# Every request hits the database
# uncomment CACHE_TYPE = "NullCache" in config-bench.py
# SPKREPO_CONFIG=$PWD/spkrepo/config-bench.py gunicorn -w (nproc) 'wsgi:app'
❯ wrk --latency -H 'Connection: Close' -c 100 -t 8 -d 30 'http://127.0.0.1:8000/nas/?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2'
Running 30s test @ http://127.0.0.1:8000/nas/?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2
  8 threads and 100 connections
  Thread Stats   Avg      Stdev     Max   +/- Stdev
    Latency     1.06s   359.55ms   1.46s    58.33%
    Req/Sec     7.46      7.38    38.00     69.41%
  Latency Distribution
     50%    1.33s
     75%    1.40s
     90%    1.46s
     99%    1.46s
  500 requests in 30.10s, 35.09MB read
  Socket errors: connect 0, read 0, write 0, timeout 476
Requests/sec:     16.61
Transfer/sec:      1.17MB

## ruspk No Cache
# Every request hits the database
# RUST_LOG="warn" CACHE_TTL=0 ./target/release/ruspk
❯ wrk --latency -H 'Connection: Close' -c 100 -t 8 -d 30 'http://localhost:8080/nas?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2'
Running 30s test @ http://localhost:8080/nas?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2
  8 threads and 100 connections
  Thread Stats   Avg      Stdev     Max   +/- Stdev
    Latency   257.09ms   96.09ms 679.99ms   65.41%
    Req/Sec    46.58     19.30   120.00     69.10%
  Latency Distribution
     50%  249.51ms
     75%  322.56ms
     90%  388.30ms
     99%  493.87ms
  11157 requests in 30.06s, 685.06MB read
Requests/sec:    371.13
Transfer/sec:     22.79MB

## spkrepo wsgi FileSystemCache
# SPKREPO_CONFIG=$PWD/spkrepo/config-bench.py gunicorn -w (nproc) 'wsgi:app'
❯ wrk --latency -H 'Connection: Close' -c 100 -t 8 -d 30 'http://127.0.0.1:8000/nas/?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2'
Running 30s test @ http://127.0.0.1:8000/nas/?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2
  8 threads and 100 connections
  Thread Stats   Avg      Stdev     Max   +/- Stdev
    Latency    38.02ms   67.84ms 904.39ms   97.85%
    Req/Sec   415.64     34.48   474.00     85.67%
  Latency Distribution
     50%   28.74ms
     75%   29.07ms
     90%   29.53ms
     99%  475.55ms
  97108 requests in 30.05s, 6.65GB read
Requests/sec:   3231.25
Transfer/sec:    226.74MB

## rusk memory cache
# RUST_LOG="warn" ./target/release/ruspk
❯ wrk --latency -H 'Connection: Close' -c 100 -t 8 -d 30 'http://localhost:8080/nas?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2'
Running 30s test @ http://localhost:8080/nas?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2
  8 threads and 100 connections
  Thread Stats   Avg      Stdev     Max   +/- Stdev
    Latency     1.58ms    2.16ms  84.95ms   91.06%
    Req/Sec     7.86k   617.07    11.84k    73.46%
  Latency Distribution
     50%    0.93ms
     75%    1.99ms
     90%    3.52ms
     99%   10.25ms
  1881521 requests in 30.10s, 112.82GB read
Requests/sec:  62514.48
Transfer/sec:      3.75GB

## spkrepo wsgi RedisCache
# SPKREPO_CONFIG=$PWD/spkrepo/config-bench.py gunicorn -w (nproc) 'wsgi:app'
❯ wrk --latency -H 'Connection: Close' -c 100 -t 8 -d 30 'http://127.0.0.1:8000/nas/?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2'
Running 30s test @ http://127.0.0.1:8000/nas/?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86_64&minor=2
  8 threads and 100 connections
  Thread Stats   Avg      Stdev     Max   +/- Stdev
    Latency    34.41ms    4.35ms  81.63ms   95.48%
    Req/Sec   349.34     34.03   393.00     92.85%
  Latency Distribution
     50%   33.56ms
     75%   34.36ms
     90%   36.00ms
     99%   58.46ms
  83674 requests in 30.10s, 5.73GB read
Requests/sec:   2779.90
Transfer/sec:    195.07MB

```
