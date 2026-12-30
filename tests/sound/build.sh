#!/bin/sh
# Builds the sound test, for a Playdate and for the Simulator: tests/sound/SoundTest.pdx
set -e; cd "$(dirname "$0")"; SDK=${PLAYDATE_SDK_PATH:-$HOME/Developer/PlaydateSDK}; mkdir -p Source/sounds; cp "$SDK/C_API/Examples/bach.mid/Source/bach.mid" Source/bach.mid
python3 ../draw/sounds.py; cp ../draw/Source/sounds/tone.wav Source/sounds/; mkdir -p Source/mp3; cp mp3/*.mp3 Source/mp3/
python3 -c "import wave, math, struct; w = wave.open('Source/sounds/tone32.wav', 'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(32000); w.writeframes(struct.pack('<16000h', *[int(12000 * math.sin(k * .05)) for k in range(16000)])); w.close()"
arm-none-eabi-gcc -mthumb -mcpu=cortex-m7 -mfloat-abi=hard -mfpu=fpv5-sp-d16 -D__FPU_USED=1 -O2 -mword-relocations -fno-common -ffunction-sections -fdata-sections -DTARGET_PLAYDATE=1 -DTARGET_EXTENSION=1 -I "$SDK/C_API" -w \
  -nostartfiles -T"$SDK/C_API/buildsupport/link_map.ld" -Wl,--gc-sections,--no-warn-mismatch,--emit-relocs main.c "$SDK/C_API/buildsupport/setup.c" -o Source/pdex.elf
[ "$(uname)" = Darwin ] && clang -dynamiclib -O1 -DTARGET_SIMULATOR=1 -DTARGET_EXTENSION=1 -I "$SDK/C_API" -w main.c "$SDK/C_API/buildsupport/setup.c" -o Source/pdex.dylib
"$SDK/bin/pdc" Source SoundTest.pdx
