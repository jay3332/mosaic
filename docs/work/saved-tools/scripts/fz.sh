# fz.sh <part> <from> <count each> <name>: three processes with one processor each, because each generator thread needs a stack of 512 MB. In pieces
# of 250, because a program that wants more memory than our limit ends its process.
part=$1; from=$2; count=$3; name=$4; i=0
for cpu in 13 14 29; do
  ( : > ~/mosaic-work/scratch/lent/$name.$i.txt
    for at in $(seq $((from + i * count)) 250 $((from + (i + 1) * count - 1))); do
      taskset -c $cpu ~/mosaic-work/scratch/lent/${FUZZ:-mosaic-fuzz-now} run pure --from $at --count 250 --size ${SIZE:-3} --parts interp,$part --jobs 1 --without counting,services >> ~/mosaic-work/scratch/lent/$name.$i.txt 2>&1
    done ) &
  i=$((i + 1))
done
wait
