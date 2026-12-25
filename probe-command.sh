cargo test -p mosaic_js --test library --no-run
timeout -s KILL 300 cargo test -p mosaic_js --test library -- private_members words json
sleep 1
for d in target/tmp/library_*; do
  echo "== $d"; read file n < $d/at.txt; echo "at $file $n of $(wc -l < $d/$file.txt)"; sed -n "$((n+1))p" $d/$file.txt
  [ -f $d/slow.txt ] && while read file n ms; do echo "slow $ms $(sed -n "$((n+1))p" $d/$file.txt)"; done < $d/slow.txt
done
exit 1
