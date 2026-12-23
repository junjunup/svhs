Set Width 1000
Set Height 560
Set Padding 20
Set FontSize 18
Type "for i in $(seq 1 100); do printf '\e[3%dm[%03d]\e[0m compiling module_%d ... \e[32mok\e[0m\n' $((i%7+1)) $i $i; sleep 0.04; done"
Enter
Sleep 5s
