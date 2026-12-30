#!/bin/sh
# Builds the speed tests: bench/SpeedTest.pdx, and bench/SystemSpeed.pdx with pictures, a font and sounds of the drawing test (build that first), and bench/SoundSpeed.pdx.
set -e; cd "$(dirname "$0")"; SDK=${PLAYDATE_SDK_PATH:-$HOME/Developer/PlaydateSDK}
arm-none-eabi-gcc -mthumb -mcpu=cortex-m7 -mfloat-abi=hard -mfpu=fpv5-sp-d16 -D__FPU_USED=1 -O2 -fno-ipa-ra -mword-relocations -fno-common -ffunction-sections -fdata-sections -DTARGET_PLAYDATE=1 -DTARGET_EXTENSION=1 -I "$SDK/C_API" -w \
  -nostartfiles -T"$SDK/C_API/buildsupport/link_map.ld" -Wl,--gc-sections,--no-warn-mismatch,--emit-relocs main.c "$SDK/C_API/buildsupport/setup.c" -o Source/pdex.elf
if arm-none-eabi-readelf -r Source/pdex.elf | grep -E 'MOVW|MOVT' >/dev/null; then echo "addresses that the Playdate cannot adjust"; exit 1; fi
"$SDK/bin/pdc" Source SpeedTest.pdx
mkdir -p system/Source/images system/Source/fonts system/Source/sounds; cp ../tests/draw/Source/images/face.png ../tests/draw/Source/images/wide.png system/Source/images/; cp ../tests/draw/Source/fonts/* system/Source/fonts/; cp ../tests/draw/Source/sounds/*.wav system/Source/sounds/
arm-none-eabi-gcc -mthumb -mcpu=cortex-m7 -mfloat-abi=hard -mfpu=fpv5-sp-d16 -D__FPU_USED=1 -O2 -mword-relocations -fno-common -ffunction-sections -fdata-sections -DTARGET_PLAYDATE=1 -DTARGET_EXTENSION=1 -I "$SDK/C_API" -w \
  -nostartfiles -T"$SDK/C_API/buildsupport/link_map.ld" -Wl,--gc-sections,--no-warn-mismatch,--emit-relocs system/main.c "$SDK/C_API/buildsupport/setup.c" -o system/Source/pdex.elf
"$SDK/bin/pdc" system/Source SystemSpeed.pdx
mkdir -p sound/Source/sounds; cp ../tests/draw/Source/sounds/*.wav ../tests/sound/mp3/*.mp3 sound/Source/sounds/
arm-none-eabi-gcc -mthumb -mcpu=cortex-m7 -mfloat-abi=hard -mfpu=fpv5-sp-d16 -D__FPU_USED=1 -O2 -mword-relocations -fno-common -ffunction-sections -fdata-sections -DTARGET_PLAYDATE=1 -DTARGET_EXTENSION=1 -I "$SDK/C_API" -w \
  -nostartfiles -T"$SDK/C_API/buildsupport/link_map.ld" -Wl,--gc-sections,--no-warn-mismatch,--emit-relocs sound/main.c "$SDK/C_API/buildsupport/setup.c" -o sound/Source/pdex.elf
"$SDK/bin/pdc" sound/Source SoundSpeed.pdx
