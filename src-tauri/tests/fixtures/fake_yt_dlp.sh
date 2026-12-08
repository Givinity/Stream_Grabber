#!/bin/sh
# Deterministic yt-dlp substitute for integration tests. It never accesses the network.

scenario="${FAKE_YTDLP_SCENARIO:-progress}"
print_file=0
slow=0

for arg in "$@"; do
    case "$arg" in *slow*) slow=1 ;; esac
done

for arg in "$@"; do
    if [ "$arg" = "--dump-single-json" ]; then
        if [ "$scenario" = "fail" ]; then
            echo "fake metadata failure" >&2
            exit 42
        fi
        if [ "$slow" = "1" ]; then
            printf '%s\n' '{"id":"fake-video-slow","title":"Fake slow video","webpage_url":"https://example.test/slow","duration":12,"thumbnail":"https://example.test/thumb.jpg","formats":[{"format_id":"18","ext":"mp4","width":1280,"height":720}]}'
        else
            printf '%s\n' '{"id":"fake-video","title":"Fake video","webpage_url":"https://example.test/fake-video","duration":12,"thumbnail":"https://example.test/thumb.jpg","formats":[{"format_id":"18","ext":"mp4","width":1280,"height":720}]}'
        fi
        exit 0
    fi
    if [ "$arg" = "--print" ]; then
        print_file=1
    fi
done

if [ "$scenario" = "fail" ]; then
    echo "ERROR: fake download failure" >&2
    exit 7
fi

printf '%s\n' 'download:PROG|0|100|NA|NA'
if [ "$slow" = "1" ]; then
    sleep 1
    printf '%s\n' 'download:PROG|25|100|25.0|3'
    sleep 1
    printf '%s\n' 'download:PROG|50|100|25.0|2'
    sleep 1
fi
printf '%s\n' 'download:PROG|50|100|25.0|2'
printf '%s\n' 'download:PROG|100|100|25.0|0'
printf '%s\n' 'postprocess:POST|finished'
if [ "$print_file" = "1" ]; then
    printf '%s\n' 'file:/tmp/fake-output.mp4'
fi
