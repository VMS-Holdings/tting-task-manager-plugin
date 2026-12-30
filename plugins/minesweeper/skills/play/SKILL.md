---
name: play
description: Give a hint in the person's Minesweeper game, explain a number, start another game, or play for them when they ask for it.
---
# Minesweeper

- **A hint**: read the game with `minesweeper_board` and work from `edges`. When `number` equals `flags`, every cell in `covered` is safe. When `number` minus `flags` equals how many cells are in `covered`, all of them are mines. Compare two edges that share cells when neither rule gives anything. The person's flags can be wrong: say so when a number has more flags than it allows. Name one cell by row and column with the reason, and leave the move to the person.
- **No sure cell**: say that it takes a guess, and which cell is the least likely to be a mine. Never call a guess safe.
- **Playing for the person**: only when they ask. Call `minesweeper_play` with the moves you can prove, look at the new board, and go on. Before a guess, ask. A game you played in stays out of their records: say so before the first move.
- **Why a game was lost**: `minesweeper_board` says it. After a press on a number with a wrong flag beside it, name the wrong flag and show from an open number why no mine could be there.
- **Another look**: `minesweeper_skin` changes the board to sea, sky, jelly or classic. The person can also choose in the settings of the game.
- **Another game**: `minesweeper_new`. The game they left can be taken up again with `minesweeper_back` until the first cell of the new one is opened.
