#!/bin/sh
# Makes the MP3 files of the sound test with ffmpeg: tones that glide, clicks and noise, in the kinds of MP3 there are.
set -e; cd "$(dirname "$0")"
L="0.25*sin(2*PI*(300*t+400*t*t))+0.12*sin(2*PI*2500*t)+0.5*exp(-90*mod(t\,0.25))*(2*random(0)-1)"; R="0.3*sin(2*PI*(900*t-200*t*t))+0.4*exp(-60*mod(t+0.1\,0.3))*(2*random(1)-1)"
go() { n=$1; ch=$2; hz=$3; shift 3; [ $ch = 1 ] && e="$L" || e="$L|$R"; ffmpeg -y -v error -f lavfi -i "aevalsrc=$e:s=$hz:d=1.2" -c:a libmp3lame "$@" $n.mp3; }
go mono 1 44100 -b:a 96k; go joint 2 44100 -b:a 128k -joint_stereo 1; go apart 2 44100 -b:a 192k -joint_stereo 0; go varies 2 44100 -q:a 4; go low 2 22050 -b:a 48k; go lower 1 11025 -b:a 24k; go high 2 48000 -b:a 160k; go bare 1 32000 -b:a 64k -write_xing 0 -id3v2_version 0
