cd ~/mosaic-work/repairs28; O=~/mosaic-work/scratch/lent/rf; export NODE_PATH=$NODE_PATH:$HOME/mosaic-work/node-web/node_modules
(cargo test -q -p mosaic_scene --lib tells_how_far 2>&1 | tail -12 > $O/t1.txt) &
(cd crates/mosaic_js/runtime && (node tests/run.mjs layer.page; node tests/run.mjs leak.page) > $O/t4.txt 2>&1) &
wait; tail -n 14 $O/t1.txt; tail -n 30 $O/t4.txt | cut -c1-400
