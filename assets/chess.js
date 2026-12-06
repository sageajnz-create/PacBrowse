(() => {
    'use strict';

    /* ==================================================================
       PacBrowse Chess - pure engine (board, rules, AI)
       Board: 64 squares, index 0 = a1 ... 63 = h8.
       Piece codes: 1-6 = white P,N,B,R,Q,K; 7-12 = black p,n,b,r,q,k.
       ================================================================== */
    const W_P = 1, W_N = 2, W_B = 3, W_R = 4, W_Q = 5, W_K = 6;
    const B_P = 7, B_N = 8, B_B = 9, B_R = 10, B_Q = 11, B_K = 12;
    const TYPE = ['', 'p', 'n', 'b', 'r', 'q', 'k', 'p', 'n', 'b', 'r', 'q', 'k'];
    const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
    const FEN_CODES = {
        P: W_P, N: W_N, B: W_B, R: W_R, Q: W_Q, K: W_K,
        p: B_P, n: B_N, b: B_B, r: B_R, q: B_Q, k: B_K,
    };

    const colorOf = (c) => (c === 0 ? '' : c <= 6 ? 'w' : 'b');
    const other = (c) => (c === 'w' ? 'b' : 'w');
    const onBoard = (f, r) => f >= 0 && f <= 7 && r >= 0 && r <= 7;

    const KNIGHT_DELTAS = [[1, 2], [2, 1], [2, -1], [1, -2], [-1, -2], [-2, -1], [-2, 1], [-1, 2]];
    const BISHOP_DIRS = [[1, 1], [1, -1], [-1, 1], [-1, -1]];
    const ROOK_DIRS = [[1, 0], [-1, 0], [0, 1], [0, -1]];
    const KING_DIRS = [...BISHOP_DIRS, ...ROOK_DIRS];

    function squareName(sq) {
        return 'abcdefgh'[sq & 7] + String((sq >> 3) + 1);
    }
    function squareFromName(name) {
        if (!name || name.length < 2) return -1;
        const f = 'abcdefgh'.indexOf(name[0].toLowerCase());
        const r = Number(name[1]) - 1;
        return onBoard(f, r) ? r * 8 + f : -1;
    }

    function fromFen(fen) {
        const parts = String(fen || START_FEN).trim().split(/\s+/);
        const rows = parts[0].split('/');
        const board = new Uint8Array(64);
        for (let r = 0; r < 8 && r < rows.length; r++) {
            let file = 0;
            const rank = 7 - r;
            for (const ch of rows[r]) {
                if (ch >= '1' && ch <= '8') {
                    file += Number(ch);
                } else if (FEN_CODES[ch]) {
                    if (file < 8) board[rank * 8 + file] = FEN_CODES[ch];
                    file++;
                }
            }
        }
        const castling = { K: false, Q: false, k: false, q: false };
        if (parts[2] && parts[2] !== '-') {
            for (const ch of parts[2]) if (ch in castling) castling[ch] = true;
        }
        return {
            board,
            turn: parts[1] === 'b' ? 'b' : 'w',
            castling,
            ep: parts[3] && parts[3] !== '-' ? squareFromName(parts[3]) : -1,
            half: Number(parts[4] || 0),
            full: Number(parts[5] || 1),
        };
    }

    function initialState() {
        return fromFen(START_FEN);
    }

    function boardKey(board) {
        let s = '';
        for (let i = 0; i < 64; i++) s += String.fromCharCode(65 + board[i]);
        return s;
    }

    function positionKey(st) {
        const c = st.castling;
        return boardKey(st.board) + st.turn + (c.K ? 'K' : '') + (c.Q ? 'Q' : '') +
            (c.k ? 'k' : '') + (c.q ? 'q' : '') + ':' + st.ep;
    }

    function kingSquare(board, color) {
        const king = color === 'w' ? W_K : B_K;
        for (let i = 0; i < 64; i++) if (board[i] === king) return i;
        return -1;
    }

    function isSquareAttacked(board, sq, by) {
        if (sq < 0) return false;
        const f = sq & 7, r = sq >> 3;
        const pawnRank = r + (by === 'w' ? -1 : 1);
        if (pawnRank >= 0 && pawnRank <= 7) {
            const pawn = by === 'w' ? W_P : B_P;
            for (const df of [-1, 1]) {
                const nf = f + df;
                if (nf >= 0 && nf <= 7 && board[pawnRank * 8 + nf] === pawn) return true;
            }
        }
        const knight = by === 'w' ? W_N : B_N;
        for (const [df, dr] of KNIGHT_DELTAS) {
            const nf = f + df, nr = r + dr;
            if (onBoard(nf, nr) && board[nr * 8 + nf] === knight) return true;
        }
        const king = by === 'w' ? W_K : B_K;
        for (const [df, dr] of KING_DIRS) {
            const nf = f + df, nr = r + dr;
            if (onBoard(nf, nr) && board[nr * 8 + nf] === king) return true;
        }
        for (const [df, dr] of BISHOP_DIRS) {
            let nf = f + df, nr = r + dr;
            while (onBoard(nf, nr)) {
                const p = board[nr * 8 + nf];
                if (p) {
                    if (colorOf(p) === by && (TYPE[p] === 'b' || TYPE[p] === 'q')) return true;
                    break;
                }
                nf += df; nr += dr;
            }
        }
        for (const [df, dr] of ROOK_DIRS) {
            let nf = f + df, nr = r + dr;
            while (onBoard(nf, nr)) {
                const p = board[nr * 8 + nf];
                if (p) {
                    if (colorOf(p) === by && (TYPE[p] === 'r' || TYPE[p] === 'q')) return true;
                    break;
                }
                nf += df; nr += dr;
            }
        }
        return false;
    }

    function inCheck(st, color = st.turn) {
        const ks = kingSquare(st.board, color);
        return ks >= 0 && isSquareAttacked(st.board, ks, other(color));
    }

    function pseudoMoves(st) {
        const moves = [];
        const board = st.board;
        const me = st.turn;
        const rankDir = me === 'w' ? 1 : -1;
        const pawn = me === 'w' ? W_P : B_P;
        const promoRank = me === 'w' ? 7 : 0;

        const addPawn = (from, to, captured, flags) => {
            if ((to >> 3) === promoRank) {
                for (const promo of me === 'w' ? [W_Q, W_R, W_B, W_N] : [B_Q, B_R, B_B, B_N]) {
                    moves.push({ from, to, piece: pawn, captured, promo, flags });
                }
            } else {
                moves.push({ from, to, piece: pawn, captured, promo: 0, flags });
            }
        };

        for (let from = 0; from < 64; from++) {
            const piece = board[from];
            if (!piece || colorOf(piece) !== me) continue;
            const type = TYPE[piece];
            const f = from & 7, r = from >> 3;

            if (type === 'p') {
                const oneR = r + rankDir;
                if (oneR >= 0 && oneR <= 7) {
                    const one = oneR * 8 + f;
                    if (!board[one]) {
                        addPawn(from, one, 0, '');
                        const startR = me === 'w' ? 1 : 6;
                        const two = (r + rankDir * 2) * 8 + f;
                        if (r === startR && !board[two]) {
                            moves.push({ from, to: two, piece, captured: 0, promo: 0, flags: 'dbl' });
                        }
                    }
                    for (const df of [-1, 1]) {
                        const nf = f + df;
                        if (nf < 0 || nf > 7) continue;
                        const to = oneR * 8 + nf;
                        const target = board[to];
                        if (target && colorOf(target) !== me) {
                            addPawn(from, to, target, '');
                        } else if (!target && to === st.ep) {
                            const capSq = to - rankDir * 8;
                            moves.push({ from, to, piece, captured: board[capSq], promo: 0, flags: 'ep' });
                        }
                    }
                }
            } else if (type === 'n') {
                for (const [df, dr] of KNIGHT_DELTAS) {
                    const nf = f + df, nr = r + dr;
                    if (!onBoard(nf, nr)) continue;
                    const to = nr * 8 + nf;
                    if (!board[to] || colorOf(board[to]) !== me) {
                        moves.push({ from, to, piece, captured: board[to], promo: 0, flags: '' });
                    }
                }
            } else if (type === 'b' || type === 'r' || type === 'q') {
                const dirs = type === 'b' ? BISHOP_DIRS : type === 'r' ? ROOK_DIRS : KING_DIRS;
                for (const [df, dr] of dirs) {
                    let nf = f + df, nr = r + dr;
                    while (onBoard(nf, nr)) {
                        const to = nr * 8 + nf;
                        const target = board[to];
                        if (!target) {
                            moves.push({ from, to, piece, captured: 0, promo: 0, flags: '' });
                        } else {
                            if (colorOf(target) !== me) {
                                moves.push({ from, to, piece, captured: target, promo: 0, flags: '' });
                            }
                            break;
                        }
                        nf += df; nr += dr;
                    }
                }
            } else if (type === 'k') {
                for (const [df, dr] of KING_DIRS) {
                    const nf = f + df, nr = r + dr;
                    if (!onBoard(nf, nr)) continue;
                    const to = nr * 8 + nf;
                    if (!board[to] || colorOf(board[to]) !== me) {
                        moves.push({ from, to, piece, captured: board[to], promo: 0, flags: '' });
                    }
                }
                const enemy = other(me);
                if (me === 'w' && from === 4) {
                    if (st.castling.K && !board[5] && !board[6] && board[7] === W_R &&
                        !isSquareAttacked(board, 4, enemy) && !isSquareAttacked(board, 5, enemy) &&
                        !isSquareAttacked(board, 6, enemy)) {
                        moves.push({ from, to: 6, piece, captured: 0, promo: 0, flags: 'castle-k' });
                    }
                    if (st.castling.Q && !board[3] && !board[2] && !board[1] && board[0] === W_R &&
                        !isSquareAttacked(board, 4, enemy) && !isSquareAttacked(board, 3, enemy) &&
                        !isSquareAttacked(board, 2, enemy)) {
                        moves.push({ from, to: 2, piece, captured: 0, promo: 0, flags: 'castle-q' });
                    }
                } else if (me === 'b' && from === 60) {
                    if (st.castling.k && !board[61] && !board[62] && board[63] === B_R &&
                        !isSquareAttacked(board, 60, enemy) && !isSquareAttacked(board, 61, enemy) &&
                        !isSquareAttacked(board, 62, enemy)) {
                        moves.push({ from, to: 62, piece, captured: 0, promo: 0, flags: 'castle-k' });
                    }
                    if (st.castling.q && !board[59] && !board[58] && !board[57] && board[56] === B_R &&
                        !isSquareAttacked(board, 60, enemy) && !isSquareAttacked(board, 59, enemy) &&
                        !isSquareAttacked(board, 58, enemy)) {
                        moves.push({ from, to: 58, piece, captured: 0, promo: 0, flags: 'castle-q' });
                    }
                }
            }
        }
        return moves;
    }

    function makeMove(st, m) {
        const board = st.board.slice();
        const castling = { ...st.castling };
        const me = colorOf(m.piece);
        const rankDir = me === 'w' ? 1 : -1;
        board[m.from] = 0;
        if (m.flags === 'ep') board[m.to - rankDir * 8] = 0;
        board[m.to] = m.promo || m.piece;
        if (m.flags === 'castle-k') {
            const rf = me === 'w' ? 7 : 63;
            const rt = me === 'w' ? 5 : 61;
            board[rt] = board[rf];
            board[rf] = 0;
        } else if (m.flags === 'castle-q') {
            const rf = me === 'w' ? 0 : 56;
            const rt = me === 'w' ? 3 : 59;
            board[rt] = board[rf];
            board[rf] = 0;
        }
        const type = TYPE[m.piece];
        if (type === 'k') {
            if (me === 'w') { castling.K = false; castling.Q = false; }
            else { castling.k = false; castling.q = false; }
        }
        if (m.from === 7 || m.to === 7) castling.K = false;
        if (m.from === 0 || m.to === 0) castling.Q = false;
        if (m.from === 63 || m.to === 63) castling.k = false;
        if (m.from === 56 || m.to === 56) castling.q = false;
        return {
            board,
            turn: other(me),
            castling,
            ep: m.flags === 'dbl' ? m.from + rankDir * 8 : -1,
            half: (type === 'p' || m.captured) ? 0 : st.half + 1,
            full: st.full + (me === 'b' ? 1 : 0),
        };
    }

    function legalMoves(st) {
        const me = st.turn;
        const enemy = other(me);
        const out = [];
        for (const m of pseudoMoves(st)) {
            const next = makeMove(st, m);
            const ks = kingSquare(next.board, me);
            if (ks < 0 || !isSquareAttacked(next.board, ks, enemy)) out.push(m);
        }
        return out;
    }

    function insufficientMaterial(board) {
        const pieces = [];
        for (let i = 0; i < 64; i++) {
            if (board[i] && TYPE[board[i]] !== 'k') pieces.push({ code: board[i], sq: i });
        }
        if (pieces.length === 0) return true;
        if (pieces.length === 1 && (TYPE[pieces[0].code] === 'b' || TYPE[pieces[0].code] === 'n')) return true;
        // Bishops only, all on the same color complex: mate is impossible.
        if (pieces.every(p => TYPE[p.code] === 'b')) {
            const colors = new Set(pieces.map(p => ((p.sq & 7) + (p.sq >> 3)) % 2));
            if (colors.size === 1) return true;
        }
        return false;
    }

    // repCount: how many times the current position has occurred (>= 1).
    function status(st, repCount = 1) {
        const moves = legalMoves(st);
        if (moves.length === 0) return inCheck(st) ? 'checkmate' : 'stalemate';
        if (st.half >= 100) return 'draw-fifty';
        if (repCount >= 3) return 'draw-repetition';
        if (insufficientMaterial(st.board)) return 'draw-material';
        return 'ongoing';
    }

    function moveToSan(st, m) {
        const type = TYPE[m.piece];
        if (m.flags === 'castle-k') return 'O-O';
        if (m.flags === 'castle-q') return 'O-O-O';
        const target = squareName(m.to);
        let san = '';
        if (type === 'p') {
            san = m.captured ? 'abcdefgh'[m.from & 7] + 'x' + target : target;
            if (m.promo) san += '=' + TYPE[m.promo].toUpperCase();
        } else {
            san = type.toUpperCase();
            // Disambiguation.
            const same = legalMoves(st).filter(o =>
                o.to === m.to && o.piece === m.piece && o.from !== m.from);
            if (same.length) {
                const sameFile = same.some(o => (o.from & 7) === (m.from & 7));
                const sameRank = same.some(o => (o.from >> 3) === (m.from >> 3));
                if (!sameFile) san += 'abcdefgh'[m.from & 7];
                else if (!sameRank) san += String((m.from >> 3) + 1);
                else san += squareName(m.from);
            }
            if (m.captured) san += 'x';
            san += target;
        }
        const next = makeMove(st, m);
        const nextMoves = legalMoves(next);
        if (nextMoves.length === 0) {
            san += inCheck(next) ? '#' : '+';
        } else if (inCheck(next)) {
            san += '+';
        }
        return san;
    }

    /* ---------------- Evaluation & search ---------------- */
    const VALUE = { p: 100, n: 320, b: 335, r: 500, q: 900, k: 0 };
    const MATE = 100000;

    // Standard simplified-evaluation tables, written a8..h1. Index through
    // pstIndex() to use them on our a1..h8 board.
    const PST = {
        p: [
            0, 0, 0, 0, 0, 0, 0, 0,
            50, 50, 50, 50, 50, 50, 50, 50,
            10, 10, 20, 30, 30, 20, 10, 10,
            5, 5, 10, 25, 25, 10, 5, 5,
            0, 0, 0, 20, 20, 0, 0, 0,
            5, -5, -10, 0, 0, -10, -5, 5,
            5, 10, 10, -20, -20, 10, 10, 5,
            0, 0, 0, 0, 0, 0, 0, 0,
        ],
        n: [
            -50, -40, -30, -30, -30, -30, -40, -50,
            -40, -20, 0, 0, 0, 0, -20, -40,
            -30, 0, 10, 15, 15, 10, 0, -30,
            -30, 5, 15, 20, 20, 15, 5, -30,
            -30, 0, 15, 20, 20, 15, 0, -30,
            -30, 5, 10, 15, 15, 10, 5, -30,
            -40, -20, 0, 5, 5, 0, -20, -40,
            -50, -40, -30, -30, -30, -30, -40, -50,
        ],
        b: [
            -20, -10, -10, -10, -10, -10, -10, -20,
            -10, 0, 0, 0, 0, 0, 0, -10,
            -10, 0, 5, 10, 10, 5, 0, -10,
            -10, 5, 5, 10, 10, 5, 5, -10,
            -10, 0, 10, 10, 10, 10, 0, -10,
            -10, 10, 10, 10, 10, 10, 10, -10,
            -10, 5, 0, 0, 0, 0, 5, -10,
            -20, -10, -10, -10, -10, -10, -10, -20,
        ],
        r: [
            0, 0, 0, 0, 0, 0, 0, 0,
            5, 10, 10, 10, 10, 10, 10, 5,
            -5, 0, 0, 0, 0, 0, 0, -5,
            -5, 0, 0, 0, 0, 0, 0, -5,
            -5, 0, 0, 0, 0, 0, 0, -5,
            -5, 0, 0, 0, 0, 0, 0, -5,
            -5, 0, 0, 0, 0, 0, 0, -5,
            0, 0, 0, 5, 5, 0, 0, 0,
        ],
        q: [
            -20, -10, -10, -5, -5, -10, -10, -20,
            -10, 0, 0, 0, 0, 0, 0, -10,
            -10, 0, 5, 5, 5, 5, 0, -10,
            -5, 0, 5, 5, 5, 5, 0, -5,
            0, 0, 5, 5, 5, 5, 0, -5,
            -10, 5, 5, 5, 5, 5, 0, -10,
            -10, 0, 5, 0, 0, 0, 0, -10,
            -20, -10, -10, -5, -5, -10, -10, -20,
        ],
        k: [
            -30, -40, -40, -50, -50, -40, -40, -30,
            -30, -40, -40, -50, -50, -40, -40, -30,
            -30, -40, -40, -50, -50, -40, -40, -30,
            -30, -40, -40, -50, -50, -40, -40, -30,
            -20, -30, -30, -40, -40, -30, -30, -20,
            -10, -20, -20, -20, -20, -20, -20, -10,
            20, 20, 0, 0, 0, 0, 20, 20,
            20, 30, 10, 0, 0, 10, 30, 20,
        ],
        kEnd: [
            -50, -40, -30, -20, -20, -30, -40, -50,
            -30, -20, -10, 0, 0, -10, -20, -30,
            -30, -10, 20, 30, 30, 20, -10, -30,
            -30, -10, 30, 40, 40, 30, -10, -30,
            -30, -10, 30, 40, 40, 30, -10, -30,
            -30, -10, 20, 30, 30, 20, -10, -30,
            -30, -30, 0, 0, 0, 0, -30, -30,
            -50, -30, -30, -30, -30, -30, -30, -50,
        ],
    };

    // Map our a1-based square to the a8-first table index.
    function pstIndex(sq) {
        return ((7 - (sq >> 3)) << 3) | (sq & 7);
    }

    function materialPhase(board) {
        let total = 0;
        for (let i = 0; i < 64; i++) {
            const t = TYPE[board[i]];
            if (t && t !== 'p' && t !== 'k') total += VALUE[t];
        }
        return total;
    }

    function evaluate(st) {
        const board = st.board;
        const phase = materialPhase(board);
        const endgame = phase < 1400;
        let score = 0;
        let whiteBishops = 0, blackBishops = 0;
        for (let i = 0; i < 64; i++) {
            const p = board[i];
            if (!p) continue;
            const t = TYPE[p];
            const white = p <= 6;
            if (t === 'b') { if (white) whiteBishops++; else blackBishops++; }
            const idx = white ? pstIndex(i) : pstIndex(i ^ 56);
            const table = t === 'k' ? (endgame ? PST.kEnd : PST.k) : PST[t];
            const v = VALUE[t] + table[idx];
            score += white ? v : -v;
        }
        if (whiteBishops >= 2) score += 25;
        if (blackBishops >= 2) score -= 25;
        return score;
    }

    function moveScore(m) {
        let s = 0;
        if (m.captured) s += 1000 + VALUE[TYPE[m.captured]] * 10 - VALUE[TYPE[m.piece]];
        if (m.promo) s += 800 + VALUE[TYPE[m.promo]];
        if (m.flags === 'castle-k' || m.flags === 'castle-q') s += 40;
        return s;
    }

    function orderMoves(moves) {
        return moves
            .map(m => ({ m, s: moveScore(m) }))
            .sort((a, b) => b.s - a.s)
            .map(o => o.m);
    }

    let searchNodes = 0;
    let searchLimit = 0;

    function quiesce(st, alpha, beta, qdepth) {
        searchNodes++;
        const stand = evaluate(st) * (st.turn === 'w' ? 1 : -1);
        if (stand >= beta) return beta;
        if (stand > alpha) alpha = stand;
        if (qdepth >= 4 || searchNodes > searchLimit) return alpha;
        const moves = orderMoves(legalMoves(st).filter(m => m.captured || m.promo));
        for (const m of moves) {
            const score = -quiesce(makeMove(st, m), -beta, -alpha, qdepth + 1);
            if (score >= beta) return beta;
            if (score > alpha) alpha = score;
        }
        return alpha;
    }

    function negamax(st, depth, alpha, beta, ply) {
        searchNodes++;
        if (searchNodes > searchLimit) return evaluate(st) * (st.turn === 'w' ? 1 : -1);
        const moves = legalMoves(st);
        if (moves.length === 0) return inCheck(st) ? -MATE + ply : 0;
        if (depth <= 0) return quiesce(st, alpha, beta, 0);
        let best = -Infinity;
        for (const m of orderMoves(moves)) {
            const score = -negamax(makeMove(st, m), depth - 1, -beta, -alpha, ply + 1);
            if (score > best) best = score;
            if (score > alpha) alpha = score;
            if (alpha >= beta) break;
        }
        return best;
    }

    // A tiny opening book keeps the AI from shuffling pawns around in the
    // first moves. Lines are replayed at load so keys always match our board.
    const OPENING_LINES = [
        ['e2e4', 'e7e5', 'g1f3', 'b8c6', 'f1b5'], // Ruy Lopez
        ['e2e4', 'e7e5', 'g1f3', 'b8c6', 'f1c4'], // Italian
        ['e2e4', 'e7e5', 'g1f3', 'g8f6'],         // Petrov
        ['e2e4', 'c7c5', 'g1f3', 'd7d6'],         // Sicilian
        ['e2e4', 'c7c5', 'c2c3'],                 // Sicilian, Alapin
        ['e2e4', 'e7e6', 'd2d4'],                 // French
        ['e2e4', 'c7c6', 'd2d4'],                 // Caro-Kann
        ['d2d4', 'd7d5', 'c2c4', 'e7e6'],         // QGD
        ['d2d4', 'g8f6', 'c2c4', 'g7g6'],         // King's Indian
        ['d2d4', 'd7d5', 'g1f3'],                 // Queen's pawn
        ['c2c4', 'e7e5', 'b1c3'],                 // English
        ['g1f3', 'd7d5', 'g2g3'],                 // Reti
        ['e2e4', 'e7e5', 'f1c4'],                 // Bishop's opening
    ];
    const OPENING_BOOK = (() => {
        const book = new Map();
        for (const line of OPENING_LINES) {
            let st = initialState();
            for (const mv of line) {
                const from = squareFromName(mv.slice(0, 2));
                const to = squareFromName(mv.slice(2, 4));
                const key = boardKey(st.board) + st.turn;
                const entry = book.get(key) || [];
                if (!entry.some(e => e.from === from && e.to === to)) entry.push({ from, to });
                book.set(key, entry);
                const legal = legalMoves(st).find(m => m.from === from && m.to === to);
                if (!legal) break;
                st = makeMove(st, legal);
            }
        }
        return book;
    })();

    function openingMove(st) {
        const wants = OPENING_BOOK.get(boardKey(st.board) + st.turn);
        if (!wants) return null;
        const legal = legalMoves(st);
        const options = wants
            .map(w => legal.find(m => m.from === w.from && m.to === w.to))
            .filter(Boolean);
        return options.length ? options[Math.floor(Math.random() * options.length)] : null;
    }

    // level: 1 = Easy, 2 = Normal, 3 = Hard.
    // seenKeys: position keys already reached this game, so the AI does not
    // shuffle into a threefold repetition when it has something better.
    function bestMove(st, level = 2, seenKeys = null) {
        if (level >= 2) {
            const book = openingMove(st);
            if (book) return book;
        }
        const depth = level >= 3 ? 3 : level === 2 ? 2 : 1;
        const moves = orderMoves(legalMoves(st));
        if (moves.length === 0) return null;
        searchNodes = 0;
        searchLimit = level >= 3 ? 160000 : level === 2 ? 60000 : 20000;
        const scored = [];
        let alpha = -Infinity;
        for (const m of moves) {
            let score = -negamax(makeMove(st, m), depth - 1, -Infinity, -alpha, 1);
            if (seenKeys && seenKeys.has(positionKey(makeMove(st, m)))) score -= 80;
            if (level <= 1) score += (Math.random() - 0.5) * 120;
            scored.push({ m, score });
            if (score > alpha) alpha = score;
        }
        const top = Math.max(...scored.map(s => s.score));
        const margin = level >= 3 ? 10 : level === 2 ? 30 : 140;
        const pool = scored.filter(s => s.score >= top - margin);
        return pool[Math.floor(Math.random() * pool.length)].m;
    }

    const ENGINE = {
        START_FEN,
        TYPE,
        colorOf,
        other,
        squareName,
        squareFromName,
        fromFen,
        initialState,
        positionKey,
        kingSquare,
        isSquareAttacked,
        inCheck,
        pseudoMoves,
        makeMove,
        legalMoves,
        status,
        moveToSan,
        evaluate,
        bestMove,
    };
    if (typeof window !== 'undefined') window.__pacbrowseChessEngine = ENGINE;

    if (typeof document === 'undefined') return;
    const canvas = document.getElementById('chess-canvas');
    if (!canvas) return;
    const ctx = canvas.getContext('2d');

    // ==== UI (browser only) ====
    const TAU = Math.PI * 2;
    const stageWrap = document.getElementById('pacman-stage');
    const canvasFrame = document.getElementById('pacman-frame');
    const overlay = document.getElementById('pacman-overlay');
    const overlayTitle = document.getElementById('pacman-overlay-title');
    const overlaySub = document.getElementById('pacman-overlay-sub');
    const overlayBtn = document.getElementById('pacman-start-btn');
    const scoreEl = document.getElementById('pac-score');
    const highEl = document.getElementById('pac-high');
    const levelEl = document.getElementById('pac-level');
    const livesEl = document.getElementById('pac-lives');
    const btnPause = document.getElementById('pac-btn-pause');
    const btnRestart = document.getElementById('pac-btn-restart');
    const btnExit = document.getElementById('pac-btn-exit');
    const btnOverlayCustomize = document.getElementById('pac-overlay-customize');
    const overlaySliders = document.getElementById('pac-ov-sliders');
    const pauseSearchForm = document.getElementById('pause-search-form');
    const launchPlayBtn = document.getElementById('launch-pacman-btn');

    const hasLanding = document.body.classList.contains('has-landing');
    const isArcadeOnly = () => document.body.classList.contains('arcade-only');
    const isMyGame = () => (window.__PACBROWSE_ACTIVE_GAME || 'pacman') === 'chess';

    const DIFF_NAMES = ['Easy', 'Normal', 'Hard'];
    let difficulty = (() => {
        const n = Number(localStorage.getItem('pacbrowse_chess_level') || 2);
        return n >= 1 && n <= 3 ? Math.round(n) : 2;
    })();
    let highScore = Number(window.__PACBROWSE_CHESS_HIGH || localStorage.getItem('pacbrowse_chess_high') || 0);

    // Optional painted art, injected by the host as data URIs (desktop) or
    // asset URLs (Android). Every drawing falls back to the procedural look.
    const CHESS_ART = /*CHESS_ART_JSON*/{};
    const artImages = Object.create(null);
    for (const key of Object.keys(CHESS_ART || {})) {
        const src = CHESS_ART[key];
        if (!src) continue;
        const img = new Image();
        img.onload = () => { artImages[key] = img; };
        img.src = src;
    }

    // ----- Procedural Web Audio (respects the PacBrowse Sound Mixer) -----
    const sfx = {
        ctx: null,
        getGain(channel = 'sfx') {
            const m = window.__pacbrowseGetAudioMixer ? window.__pacbrowseGetAudioMixer() : null;
            if (!m) return 0.3;
            if (m.muted) return 0;
            const chMuted = m.mixer && m.mixer.chMuted && m.mixer.chMuted[channel];
            if (chMuted) return 0;
            const master = m.mixer ? m.mixer.master : 0.85;
            const chVol = m.mixer && typeof m.mixer[channel] === 'number' ? m.mixer[channel] : 0.9;
            return Math.max(0, Math.min(1, master * chVol)) * 0.3;
        },
        ensureCtx() {
            if (!this.ctx) {
                const AC = window.AudioContext || window.webkitAudioContext;
                if (AC) this.ctx = new AC();
            }
            if (this.ctx && this.ctx.state === 'suspended') this.ctx.resume().catch(() => {});
            return this.ctx;
        },
        tone(f0, f1, dur, type = 'triangle', channel = 'sfx', vol = 1, delay = 0) {
            const g = this.getGain(channel) * vol;
            if (g <= 0.002) return;
            const c = this.ensureCtx();
            if (!c) return;
            const now = c.currentTime + delay;
            const osc = c.createOscillator();
            const gain = c.createGain();
            osc.type = type;
            osc.frequency.setValueAtTime(f0, now);
            if (f1 !== f0) osc.frequency.exponentialRampToValueAtTime(Math.max(30, f1), now + dur);
            gain.gain.setValueAtTime(0.0001, now);
            gain.gain.exponentialRampToValueAtTime(g, now + 0.008);
            gain.gain.exponentialRampToValueAtTime(0.0001, now + dur);
            osc.connect(gain);
            gain.connect(c.destination);
            osc.start(now);
            osc.stop(now + dur + 0.02);
        },
        select() { this.tone(660, 880, 0.045, 'sine', 'sfx', 0.35); },
        move() { this.tone(240, 150, 0.07, 'triangle', 'sfx', 0.8); },
        capture() {
            this.tone(180, 60, 0.16, 'sawtooth', 'sfx', 0.9);
            this.tone(440, 220, 0.08, 'triangle', 'sfx', 0.5, 0.02);
        },
        castle() {
            this.tone(300, 220, 0.07, 'triangle', 'sfx', 0.6);
            this.tone(360, 260, 0.08, 'triangle', 'sfx', 0.6, 0.08);
        },
        check() {
            this.tone(880, 660, 0.12, 'square', 'jingles', 0.45);
            this.tone(660, 440, 0.16, 'square', 'jingles', 0.4, 0.12);
        },
        promote() {
            [523, 659, 784, 1047].forEach((f, i) => this.tone(f, f, 0.12, 'triangle', 'jingles', 0.7, i * 0.07));
        },
        illegal() { this.tone(140, 110, 0.12, 'sawtooth', 'sfx', 0.5); },
        win() {
            [523, 659, 784, 1047, 1319].forEach((f, i) => this.tone(f, f, 0.2, 'triangle', 'jingles', 0.8, i * 0.11));
        },
        lose() {
            [392, 330, 262, 196].forEach((f, i) => this.tone(f, f * 0.98, 0.22, 'sawtooth', 'jingles', 0.5, i * 0.13));
        },
        draw() {
            this.tone(440, 440, 0.18, 'sine', 'jingles', 0.5);
            this.tone(330, 330, 0.24, 'sine', 'jingles', 0.45, 0.12);
        },
    };

    // ----- Game state -----
    let game = initialState();
    let stateName = 'attract'; // attract | playing | paused | gameover
    let positionKeys = [];
    let history = []; // { before, move, san, keysLength }
    let selected = -1;
    let selectedMoves = [];
    let cursor = 12; // e2
    let lastMove = null;
    let anim = null;
    let pendingPromotion = null;
    let aiThinking = false;
    let aiToken = 0;
    let drag = null;
    let hoverSquare = -1;
    let hint = null;
    let resultKind = null; // win | loss | draw
    let scoreSubmitted = false;
    let finalScore = 0;
    let particles = [];
    let bannerT0 = 0;
    let inputLocked = false;

    // ----- Canvas layout -----
    let view = {
        w: 640, h: 640, dpr: 1, sq: 60, bx: 56, by: 64,
        board: 480, gutter: 18, panel: null,
    };
    let rafId = null;
    let lastFrame = 0;

    function computeView(w, h) {
        const pad = Math.max(8, Math.min(18, Math.min(w, h) * 0.018));
        const showPanel = w >= 620 && h >= 320;
        const panelW = showPanel ? Math.min(260, Math.max(180, w * 0.25)) : 0;
        const gap = showPanel ? Math.max(12, pad) : 0;
        const boardAvailW = w - pad * 2 - panelW - gap;
        const boardAvailH = h - pad * 2;
        const gutter = Math.max(12, Math.min(22, Math.min(boardAvailW, boardAvailH) * 0.045));
        const rawSq = (Math.min(boardAvailW, boardAvailH) - gutter * 2) / 8;
        const sq = Math.max(16, Math.floor(rawSq * 2) / 2);
        const board = sq * 8;
        const frameSize = board + gutter * 2;
        const fx = pad + Math.max(0, (boardAvailW - frameSize) / 2);
        const fy = pad + Math.max(0, (boardAvailH - frameSize) / 2);
        return {
            w, h, dpr: view.dpr || 1,
            sq, bx: fx + gutter, by: fy + gutter, board, gutter,
            frame: { x: fx, y: fy, size: frameSize },
            panel: showPanel ? {
                x: fx + frameSize + gap,
                y: fy,
                w: Math.min(panelW, w - (fx + frameSize + gap) - pad),
                h: Math.min(frameSize, h - fy - pad),
                hit: {},
            } : null,
        };
    }

    function resizeCanvas() {
        if (!stageWrap || !isMyGame()) return;
        const rect = stageWrap.getBoundingClientRect();
        const arcadeOnly = isArcadeOnly();
        const padX = arcadeOnly ? 8 : (hasLanding && !document.body.classList.contains('game-active') ? 18 : 22);
        const padY = arcadeOnly ? 6 : 14;
        const availW = Math.max(200, rect.width - padX * 2);
        const availH = Math.max(200, rect.height - padY * 2);
        const cssW = Math.floor(availW);
        const cssH = Math.floor(availH);
        const dpr = Math.min(window.devicePixelRatio || 1, 2.5);
        view.dpr = dpr;
        canvas.width = Math.max(1, Math.round(cssW * dpr));
        canvas.height = Math.max(1, Math.round(cssH * dpr));
        canvas.style.width = `${cssW}px`;
        canvas.style.height = `${cssH}px`;
        if (canvasFrame) {
            canvasFrame.style.width = `${cssW}px`;
            canvasFrame.style.height = `${cssH}px`;
        }
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        view = computeView(cssW, cssH);
        spriteCache.clear();
        draw();
    }

    if (typeof ResizeObserver !== 'undefined' && stageWrap) {
        new ResizeObserver(() => resizeCanvas()).observe(stageWrap);
    }
    window.addEventListener('resize', resizeCanvas);

    function loop(now) {
        rafId = requestAnimationFrame(loop);
        if (document.hidden) return;
        if (now - lastFrame < 15) return; // ~60fps cap
        lastFrame = now;
        step(now);
        draw(now);
    }

    function ensureLoop() {
        if (rafId === null && !(hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) && !document.hidden) {
            lastFrame = 0;
            rafId = requestAnimationFrame(loop);
        }
    }

    function stopLoop() {
        if (rafId !== null) {
            cancelAnimationFrame(rafId);
            rafId = null;
        }
    }

    function step(now) {
        // Advance move animation.
        if (anim && now - anim.t0 >= anim.dur) {
            const done = anim.onDone;
            anim = null;
            if (done) done();
        }
        // Particles.
        if (particles.length) {
            particles = particles.filter(p => {
                p.x += p.vx;
                p.y += p.vy;
                p.vy += p.gravity || 0;
                p.vx *= 0.985;
                p.vy *= 0.985;
                p.rot = (p.rot || 0) + (p.vr || 0);
                p.life -= p.decay;
                return p.life > 0;
            });
        }
        if (hint && now - hint.t0 > 2600) hint = null;
    }

    // ----- Piece artwork (each piece is drawn in a 100x100 box) -----
    function addPedestal(p) {
        p.moveTo(30, 80);
        p.bezierCurveTo(30, 87, 38, 90, 50, 90);
        p.bezierCurveTo(62, 90, 70, 87, 70, 80);
        p.closePath();
    }

    function buildPiecePath(type) {
        const p = new Path2D();
        if (type === 'p') {
            p.arc(50, 31, 11, 0, TAU);
            p.moveTo(41.5, 39);
            p.bezierCurveTo(46, 46, 43, 51, 39.5, 55);
            p.bezierCurveTo(37, 60, 35.5, 68, 37, 74);
            p.bezierCurveTo(34, 76, 33, 79, 35, 80);
            p.lineTo(65, 80);
            p.bezierCurveTo(67, 79, 66, 76, 63, 74);
            p.bezierCurveTo(64.5, 68, 63, 60, 60.5, 55);
            p.bezierCurveTo(57, 51, 54, 46, 58.5, 39);
            p.closePath();
            addPedestal(p);
        } else if (type === 'r') {
            p.moveTo(31, 16); p.lineTo(31, 30); p.lineTo(38, 30); p.lineTo(38, 23);
            p.lineTo(46, 23); p.lineTo(46, 30); p.lineTo(54, 30); p.lineTo(54, 23);
            p.lineTo(62, 23); p.lineTo(62, 30); p.lineTo(69, 30); p.lineTo(69, 16);
            p.closePath();
            p.moveTo(34, 30);
            p.bezierCurveTo(36, 44, 37, 56, 35, 68);
            p.bezierCurveTo(33, 72, 33, 77, 35, 80);
            p.lineTo(65, 80);
            p.bezierCurveTo(67, 77, 67, 72, 65, 68);
            p.bezierCurveTo(63, 56, 64, 44, 66, 30);
            p.closePath();
            addPedestal(p);
        } else if (type === 'n') {
            p.moveTo(31, 45);
            p.bezierCurveTo(26, 38, 30, 29, 39, 25);
            p.lineTo(41, 11);
            p.bezierCurveTo(45, 17, 47, 19, 49, 19);
            p.lineTo(53, 9);
            p.bezierCurveTo(61, 15, 67, 25, 65, 37);
            p.bezierCurveTo(63, 47, 57, 53, 57, 63);
            p.bezierCurveTo(57, 71, 59, 76, 59, 80);
            p.lineTo(35, 80);
            p.bezierCurveTo(35, 72, 31, 64, 35, 56);
            p.bezierCurveTo(37, 52, 40, 50, 42, 47);
            p.bezierCurveTo(38, 47, 33, 46, 31, 45);
            addPedestal(p);
        } else if (type === 'b') {
            p.arc(50, 13, 4.2, 0, TAU);
            p.moveTo(50, 17);
            p.bezierCurveTo(60, 25, 65, 37, 61, 45);
            p.bezierCurveTo(57, 51, 43, 51, 39, 45);
            p.bezierCurveTo(35, 37, 40, 25, 50, 17);
            p.ellipse(50, 52, 14, 4, 0, 0, TAU);
            p.moveTo(38, 54);
            p.bezierCurveTo(36, 63, 34, 72, 36, 80);
            p.lineTo(64, 80);
            p.bezierCurveTo(66, 72, 64, 63, 62, 54);
            p.closePath();
            addPedestal(p);
        } else if (type === 'q') {
            p.arc(29, 21, 3.4, 0, TAU);
            p.arc(39.5, 13.5, 3.4, 0, TAU);
            p.arc(50, 10, 3.8, 0, TAU);
            p.arc(60.5, 13.5, 3.4, 0, TAU);
            p.arc(71, 21, 3.4, 0, TAU);
            p.moveTo(28, 24);
            p.bezierCurveTo(30, 32, 32, 38, 33, 44);
            p.lineTo(38.5, 22);
            p.lineTo(44, 44);
            p.lineTo(50, 16);
            p.lineTo(56, 44);
            p.lineTo(61.5, 22);
            p.lineTo(67, 44);
            p.bezierCurveTo(68, 38, 70, 32, 72, 24);
            p.bezierCurveTo(72, 34, 70, 42, 68, 48);
            p.lineTo(32, 48);
            p.bezierCurveTo(30, 42, 28, 34, 28, 24);
            p.closePath();
            p.ellipse(50, 50, 15, 4, 0, 0, TAU);
            p.moveTo(37, 52);
            p.bezierCurveTo(35, 62, 33, 72, 35, 80);
            p.lineTo(65, 80);
            p.bezierCurveTo(67, 72, 65, 62, 63, 52);
            p.closePath();
            addPedestal(p);
        } else if (type === 'k') {
            p.moveTo(30, 32);
            p.bezierCurveTo(28, 24, 35, 19, 40, 25);
            p.bezierCurveTo(44, 19, 47, 17, 50, 15);
            p.bezierCurveTo(53, 17, 56, 19, 60, 25);
            p.bezierCurveTo(65, 19, 72, 24, 70, 32);
            p.bezierCurveTo(69, 39, 68, 44, 66, 48);
            p.lineTo(34, 48);
            p.bezierCurveTo(32, 44, 31, 39, 30, 32);
            p.closePath();
            p.ellipse(50, 50, 15, 4, 0, 0, TAU);
            p.moveTo(37, 52);
            p.bezierCurveTo(35, 62, 33, 72, 35, 80);
            p.lineTo(65, 80);
            p.bezierCurveTo(67, 72, 65, 62, 63, 52);
            p.closePath();
            addPedestal(p);
        }
        return p;
    }

    const piecePathCache = Object.create(null);
    function piecePath(type) {
        return piecePathCache[type] || (piecePathCache[type] = buildPiecePath(type));
    }

    function pieceGradient(g, white) {
        const grad = g.createLinearGradient(0, 8, 0, 92);
        if (white) {
            grad.addColorStop(0, '#fffef8');
            grad.addColorStop(0.45, '#f3ead2');
            grad.addColorStop(0.8, '#cbbd9b');
            grad.addColorStop(1, '#9c8d6c');
        } else {
            grad.addColorStop(0, '#5b7099');
            grad.addColorStop(0.4, '#2b3a58');
            grad.addColorStop(0.8, '#111a2c');
            grad.addColorStop(1, '#060a12');
        }
        return grad;
    }

    function drawPieceDetails(g, type, white) {
        const line = white ? 'rgba(92,72,38,0.55)' : 'rgba(170,205,255,0.45)';
        const dark = white ? 'rgba(70,54,28,0.5)' : 'rgba(4,8,16,0.7)';
        g.save();
        g.lineCap = 'round';
        g.lineJoin = 'round';
        if (type === 'p') {
            g.strokeStyle = line; g.lineWidth = 1.6;
            g.beginPath(); g.ellipse(50, 50.5, 8, 2.2, 0, 0, TAU); g.stroke();
            g.beginPath(); g.moveTo(38, 78); g.quadraticCurveTo(50, 82, 62, 78); g.stroke();
        } else if (type === 'r') {
            g.strokeStyle = line; g.lineWidth = 1.5;
            g.beginPath(); g.moveTo(34.5, 36); g.lineTo(65.5, 36); g.stroke();
            g.beginPath(); g.moveTo(36, 42); g.lineTo(64, 42); g.stroke();
            for (const x of [41, 50, 59]) { g.beginPath(); g.moveTo(x, 44); g.lineTo(x, 66); g.stroke(); }
        } else if (type === 'n') {
            g.fillStyle = dark;
            g.beginPath(); g.arc(42, 33, 1.8, 0, TAU); g.fill();
            g.strokeStyle = line; g.lineWidth = 1.5;
            g.beginPath(); g.moveTo(32, 42.5); g.quadraticCurveTo(35, 44.5, 38, 43.5); g.stroke();
            g.beginPath(); g.moveTo(44, 22); g.quadraticCurveTo(52, 30, 54, 42); g.stroke();
            g.beginPath(); g.moveTo(38, 56); g.quadraticCurveTo(44, 52, 48, 48); g.stroke();
        } else if (type === 'b') {
            g.strokeStyle = line; g.lineWidth = 1.8;
            g.beginPath(); g.moveTo(55, 25); g.lineTo(47, 34); g.stroke();
            g.beginPath(); g.moveTo(50, 26); g.lineTo(50, 31); g.moveTo(47.5, 28.5); g.lineTo(52.5, 28.5); g.stroke();
            g.beginPath(); g.ellipse(50, 51, 13, 3.4, 0, 0, TAU); g.stroke();
        } else if (type === 'q') {
            g.strokeStyle = line; g.lineWidth = 1.5;
            g.beginPath(); g.ellipse(50, 49.5, 14, 3.5, 0, 0, TAU); g.stroke();
            for (const x of [36, 50, 64]) { g.beginPath(); g.moveTo(x, 54); g.lineTo(x, 76); g.stroke(); }
        } else if (type === 'k') {
            g.strokeStyle = white ? 'rgba(80,60,26,0.85)' : 'rgba(180,215,255,0.85)';
            g.lineWidth = 4.4;
            g.beginPath(); g.moveTo(50, 3.5); g.lineTo(50, 16); g.moveTo(44, 9); g.lineTo(56, 9); g.stroke();
            g.strokeStyle = line; g.lineWidth = 1.5;
            g.beginPath(); g.ellipse(50, 49.5, 14, 3.5, 0, 0, TAU); g.stroke();
            for (const x of [36, 50, 64]) { g.beginPath(); g.moveTo(x, 54); g.lineTo(x, 76); g.stroke(); }
        }
        g.restore();
    }

    function drawPieceInto(g, code) {
        const type = TYPE[code];
        const white = code <= 6;
        const path = piecePath(type);
        g.save();
        g.lineJoin = 'round';
        g.fillStyle = pieceGradient(g, white);
        g.fill(path);
        g.lineWidth = white ? 2 : 2.2;
        g.strokeStyle = white ? 'rgba(58,45,22,0.9)' : 'rgba(140,180,240,0.75)';
        g.stroke(path);
        // Top-left rim light, clipped inside the silhouette.
        g.save();
        g.clip(path);
        g.lineWidth = 5;
        g.strokeStyle = white ? 'rgba(255,255,255,0.32)' : 'rgba(160,200,255,0.2)';
        g.translate(-1.6, -1.6);
        g.stroke(path);
        g.restore();
        drawPieceDetails(g, type, white);
        g.restore();
    }

    const spriteCache = new Map();
    function pieceSprite(code, size) {
        const key = code + ':' + Math.round(size * 2) + ':' + Math.round(view.dpr * 10);
        let sp = spriteCache.get(key);
        if (sp) return sp;
        const pad = Math.max(4, size * 0.16);
        const logical = size + pad * 2;
        const px = Math.max(8, Math.ceil(logical * view.dpr));
        const c = document.createElement('canvas');
        c.width = px;
        c.height = px;
        const g = c.getContext('2d');
        g.scale(px / logical, px / logical);
        g.translate(pad, pad);
        g.scale(size / 100, size / 100);
        drawPieceInto(g, code);
        sp = { canvas: c, pad, logical };
        spriteCache.set(key, sp);
        return sp;
    }

    function drawPiece(code, cx, cy, size, opts = {}) {
        if (!code) return;
        const sp = pieceSprite(code, size);
        ctx.save();
        if (opts.alpha != null) ctx.globalAlpha *= Math.max(0, Math.min(1, opts.alpha));
        if (opts.rot) {
            ctx.translate(cx, cy);
            ctx.rotate(opts.rot);
            ctx.translate(-cx, -cy);
        }
        if (opts.glow) {
            ctx.shadowColor = opts.glow;
            ctx.shadowBlur = size * 0.4;
        }
        ctx.drawImage(sp.canvas, cx - sp.logical / 2, cy - sp.logical / 2 + (opts.dy || 0), sp.logical, sp.logical);
        ctx.restore();
    }

    // ----- Geometry helpers -----
    function roundRect(g, x, y, w, h, r) {
        const rr = Math.min(r, w / 2, h / 2);
        g.beginPath();
        g.moveTo(x + rr, y);
        g.arcTo(x + w, y, x + w, y + h, rr);
        g.arcTo(x + w, y + h, x, y + h, rr);
        g.arcTo(x, y + h, x, y, rr);
        g.arcTo(x, y, x + w, y, rr);
        g.closePath();
    }

    function squareRect(sq) {
        return {
            x: view.bx + (sq & 7) * view.sq,
            y: view.by + (7 - (sq >> 3)) * view.sq,
            w: view.sq,
            h: view.sq,
        };
    }

    function squareCenter(sq) {
        const r = squareRect(sq);
        return { x: r.x + r.w / 2, y: r.y + r.h / 2 };
    }

    function squareAt(x, y) {
        const f = Math.floor((x - view.bx) / view.sq);
        const r = Math.floor((y - view.by) / view.sq);
        if (f < 0 || f > 7 || r < 0 || r > 7) return -1;
        return (7 - r) * 8 + f;
    }

    // ----- Backdrop & board -----
    function drawBackdrop(now) {
        const { w, h } = view;
        const art = artImages.backdrop;
        if (art) {
            const scale = Math.max(w / art.width, h / art.height);
            const dw = art.width * scale;
            const dh = art.height * scale;
            ctx.drawImage(art, (w - dw) / 2, (h - dh) / 2, dw, dh);
            // Keep the board the brightest thing on screen.
            const shade = ctx.createLinearGradient(0, 0, 0, h);
            shade.addColorStop(0, 'rgba(4,7,14,0.78)');
            shade.addColorStop(0.45, 'rgba(4,7,14,0.7)');
            shade.addColorStop(1, 'rgba(4,7,14,0.88)');
            ctx.fillStyle = shade;
            ctx.fillRect(0, 0, w, h);
        } else {
            const bg = ctx.createRadialGradient(w * 0.5, h * 0.42, 30, w * 0.5, h * 0.5, Math.max(w, h) * 0.78);
            bg.addColorStop(0, '#111c34');
            bg.addColorStop(0.55, '#0a1020');
            bg.addColorStop(1, '#04060d');
            ctx.fillStyle = bg;
            ctx.fillRect(0, 0, w, h);
        }

        // Faint oversized board ghost.
        ctx.save();
        ctx.globalAlpha = art ? 0.03 : 0.05;
        const ghost = Math.max(w, h) * 0.9;
        const gx = w / 2 - ghost / 2;
        const gy = h / 2 - ghost / 2;
        const cell = ghost / 8;
        for (let r = 0; r < 8; r++) {
            for (let f = 0; f < 8; f++) {
                if ((r + f) % 2 === 0) continue;
                ctx.fillStyle = '#8fb8ff';
                ctx.fillRect(gx + f * cell, gy + r * cell, cell, cell);
            }
        }
        ctx.restore();

        // Slow drifting dust motes.
        const t = now / 1000;
        ctx.save();
        for (let i = 0; i < 24; i++) {
            const seed = i * 127.1;
            const x = ((Math.sin(seed) * 0.5 + 0.5) * w + Math.sin(t * 0.18 + i) * 22);
            const y = ((Math.cos(seed * 1.7) * 0.5 + 0.5) * h + Math.cos(t * 0.13 + i * 0.7) * 16);
            const a = 0.05 + 0.05 * (0.5 + 0.5 * Math.sin(t * 0.7 + i * 1.3));
            ctx.fillStyle = `rgba(190, 215, 255, ${a.toFixed(3)})`;
            ctx.beginPath();
            ctx.arc(x, y, i % 5 === 0 ? 1.6 : 1, 0, TAU);
            ctx.fill();
        }
        ctx.restore();
    }

    function drawBoardFrame() {
        const { frame } = view;
        ctx.save();
        ctx.shadowColor = 'rgba(0,0,0,0.8)';
        ctx.shadowBlur = 36;
        ctx.shadowOffsetY = 14;
        roundRect(ctx, frame.x, frame.y, frame.size, frame.size, 14);
        ctx.fillStyle = '#080d18';
        ctx.fill();
        ctx.restore();

        const frameGrad = ctx.createLinearGradient(frame.x, frame.y, frame.x + frame.size, frame.y + frame.size);
        frameGrad.addColorStop(0, '#f6dfa4');
        frameGrad.addColorStop(0.25, '#b98a3a');
        frameGrad.addColorStop(0.5, '#6f4e1c');
        frameGrad.addColorStop(0.75, '#d8b46a');
        frameGrad.addColorStop(1, '#8a6220');
        ctx.save();
        roundRect(ctx, frame.x, frame.y, frame.size, frame.size, 14);
        ctx.lineWidth = 2;
        ctx.strokeStyle = frameGrad;
        ctx.stroke();
        roundRect(ctx, frame.x + 4, frame.y + 4, frame.size - 8, frame.size - 8, 11);
        ctx.lineWidth = 1;
        ctx.strokeStyle = 'rgba(255,226,160,0.22)';
        ctx.stroke();

        // Corner ornaments.
        const corner = Math.min(20, frame.size * 0.05);
        const c = frame.size;
        ctx.strokeStyle = 'rgba(255,226,160,0.55)';
        ctx.lineWidth = 1.4;
        for (const [cx, cy, sx, sy] of [
            [frame.x + 9, frame.y + 9, 1, 1],
            [frame.x + c - 9, frame.y + 9, -1, 1],
            [frame.x + 9, frame.y + c - 9, 1, -1],
            [frame.x + c - 9, frame.y + c - 9, -1, -1],
        ]) {
            ctx.beginPath();
            ctx.moveTo(cx + sx * corner, cy);
            ctx.lineTo(cx, cy);
            ctx.lineTo(cx, cy + sy * corner);
            ctx.stroke();
            ctx.beginPath();
            ctx.arc(cx + sx * 3.4, cy + sy * 3.4, 1.4, 0, TAU);
            ctx.fillStyle = 'rgba(255,226,160,0.6)';
            ctx.fill();
        }
        ctx.restore();
    }

    function drawSquares() {
        const { sq, bx, by } = view;
        for (let i = 0; i < 64; i++) {
            const f = i & 7, r = i >> 3;
            const x = bx + f * sq;
            const y = by + (7 - r) * sq;
            const light = (f + r) % 2 === 1;
            const grad = ctx.createLinearGradient(x, y, x + sq, y + sq);
            if (light) {
                grad.addColorStop(0, '#35496f');
                grad.addColorStop(0.55, '#2b3d5f');
                grad.addColorStop(1, '#23324f');
            } else {
                grad.addColorStop(0, '#182338');
                grad.addColorStop(0.6, '#121a2c');
                grad.addColorStop(1, '#0d1422');
            }
            ctx.fillStyle = grad;
            ctx.fillRect(x, y, sq, sq);
            // Grain.
            ctx.fillStyle = light ? 'rgba(255,255,255,0.02)' : 'rgba(255,255,255,0.012)';
            for (let k = 0; k < 3; k++) {
                const yy = y + (((i * 37 + k * 53) % 100) / 100) * sq;
                ctx.fillRect(x + 2, yy, sq - 4, 1);
            }
            ctx.strokeStyle = light ? 'rgba(120,160,220,0.1)' : 'rgba(0,0,0,0.22)';
            ctx.strokeRect(x + 0.5, y + 0.5, sq - 1, sq - 1);
        }
    }

    function drawCoords() {
        const { sq, bx, by, gutter } = view;
        ctx.save();
        ctx.font = `${Math.max(9, Math.min(13, sq * 0.2))}px Georgia, 'Times New Roman', serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillStyle = 'rgba(226,196,138,0.8)';
        ctx.shadowColor = 'rgba(255,210,120,0.5)';
        ctx.shadowBlur = 6;
        for (let f = 0; f < 8; f++) {
            ctx.fillText('abcdefgh'[f], bx + f * sq + sq / 2, by + 8 * sq + gutter * 0.55);
        }
        for (let r = 0; r < 8; r++) {
            ctx.fillText(String(r + 1), bx - gutter * 0.55, by + (7 - r) * sq + sq / 2);
        }
        ctx.restore();
    }

    function drawHighlights(now) {
        const { sq } = view;
        const t = now / 1000;
        // Last move.
        if (lastMove) {
            for (const s of [lastMove.from, lastMove.to]) {
                const r = squareRect(s);
                ctx.fillStyle = 'rgba(255,196,80,0.13)';
                ctx.fillRect(r.x, r.y, r.w, r.h);
                ctx.strokeStyle = 'rgba(255,206,110,0.35)';
                ctx.lineWidth = 1;
                ctx.strokeRect(r.x + 1, r.y + 1, r.w - 2, r.h - 2);
            }
        }
        // Hover.
        if (hoverSquare >= 0 && hoverSquare !== selected && stateName === 'playing') {
            const r = squareRect(hoverSquare);
            ctx.fillStyle = 'rgba(255,255,255,0.045)';
            ctx.fillRect(r.x, r.y, r.w, r.h);
        }
        // Hint.
        if (hint) {
            for (const s of [hint.from, hint.to]) {
                const r = squareRect(s);
                ctx.fillStyle = 'rgba(80,220,255,0.12)';
                ctx.fillRect(r.x, r.y, r.w, r.h);
                ctx.strokeStyle = 'rgba(110,230,255,0.6)';
                ctx.lineWidth = 1.5;
                ctx.strokeRect(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
            }
        }
        // Selected square.
        if (selected >= 0) {
            const r = squareRect(selected);
            const pulse = 0.55 + 0.25 * Math.sin(t * 5);
            ctx.fillStyle = `rgba(255,206,90,${(0.16 + pulse * 0.1).toFixed(3)})`;
            ctx.fillRect(r.x, r.y, r.w, r.h);
            ctx.strokeStyle = `rgba(255,220,120,${pulse.toFixed(3)})`;
            ctx.lineWidth = 2;
            ctx.strokeRect(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
        }
        // Legal targets.
        for (const m of selectedMoves) {
            const r = squareRect(m.to);
            if (m.captured) {
                ctx.strokeStyle = 'rgba(255,120,120,0.85)';
                ctx.lineWidth = Math.max(2, sq * 0.045);
                ctx.beginPath();
                ctx.arc(r.x + r.w / 2, r.y + r.h / 2, sq * 0.36, 0, TAU);
                ctx.stroke();
            } else {
                const grad = ctx.createRadialGradient(r.x + r.w / 2, r.y + r.h / 2, 1, r.x + r.w / 2, r.y + r.h / 2, sq * 0.13);
                grad.addColorStop(0, 'rgba(255,230,150,0.95)');
                grad.addColorStop(1, 'rgba(255,190,70,0.35)');
                ctx.fillStyle = grad;
                ctx.beginPath();
                ctx.arc(r.x + r.w / 2, r.y + r.h / 2, sq * 0.11 * (1 + 0.12 * Math.sin(t * 6)), 0, TAU);
                ctx.fill();
            }
        }
        // D-pad cursor.
        if (cursorVisible && stateName === 'playing') {
            const r = squareRect(cursor);
            ctx.strokeStyle = 'rgba(110,230,255,0.8)';
            ctx.lineWidth = 2;
            ctx.setLineDash([5, 4]);
            ctx.lineDashOffset = -t * 14;
            ctx.strokeRect(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
            ctx.setLineDash([]);
        }
        // Check pulse.
        if (game && stateName !== 'attract' && inCheck(game)) {
            const ks = kingSquare(game.board, game.turn);
            if (ks >= 0) {
                const c = squareCenter(ks);
                const a = 0.28 + 0.18 * Math.sin(t * 6);
                const grad = ctx.createRadialGradient(c.x, c.y, sq * 0.1, c.x, c.y, sq * 0.62);
                grad.addColorStop(0, `rgba(255,60,80,${a.toFixed(3)})`);
                grad.addColorStop(1, 'rgba(255,30,60,0)');
                ctx.fillStyle = grad;
                ctx.fillRect(c.x - sq, c.y - sq, sq * 2, sq * 2);
            }
        }
    }

    function drawPieceShadow(x, y, rx, ry) {
        const grad = ctx.createRadialGradient(x, y, 1, x, y, rx);
        grad.addColorStop(0, 'rgba(0,0,0,0.42)');
        grad.addColorStop(1, 'rgba(0,0,0,0)');
        ctx.save();
        ctx.translate(x, y);
        ctx.scale(1, ry / rx);
        ctx.translate(-x, -y);
        ctx.fillStyle = grad;
        ctx.beginPath();
        ctx.arc(x, y, rx, 0, TAU);
        ctx.fill();
        ctx.restore();
    }

    function easeInOut(t) {
        return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
    }

    function drawPieces(now) {
        const size = view.sq * 0.82;
        for (let i = 0; i < 64; i++) {
            if (anim && i === anim.to) continue;
            if (drag && i === drag.from) continue;
            const code = game.board[i];
            if (!code) continue;
            const c = squareCenter(i);
            drawPieceShadow(c.x, c.y + size * 0.34, size * 0.36, size * 0.12);
            const lift = i === selected ? -size * 0.05 : 0;
            drawPiece(code, c.x, c.y, size, { dy: lift });
        }
        if (anim) {
            const t = Math.min(1, (now - anim.t0) / anim.dur);
            const e = easeInOut(t);
            const a = squareCenter(anim.from);
            const b = squareCenter(anim.to);
            const x = a.x + (b.x - a.x) * e;
            const y = a.y + (b.y - a.y) * e - Math.sin(e * Math.PI) * view.sq * 0.12;
            drawPieceShadow(x, b.y + size * 0.34, size * 0.36, size * 0.12);
            if (anim.captured) {
                const cap = squareCenter(anim.capturedSquare != null ? anim.capturedSquare : anim.to);
                drawPiece(anim.captured, cap.x, cap.y, size, { alpha: 1 - t, rot: t * 0.4 });
            }
            drawPiece(anim.piece, x, y, size * (1 + Math.sin(e * Math.PI) * 0.06), { glow: 'rgba(255,220,140,0.35)' });
            if (anim.rook) {
                const ra = squareCenter(anim.rook.from);
                const rb = squareCenter(anim.rook.to);
                drawPiece(anim.rook.piece, ra.x + (rb.x - ra.x) * e, ra.y + (rb.y - ra.y) * e, size);
            }
        }
        if (drag) {
            drawPiece(drag.piece, drag.x, drag.y, size * 1.06, { glow: 'rgba(255,215,120,0.55)' });
        }
    }

    function spawnParticles(x, y, colors, count = 14, speed = 3) {
        for (let i = 0; i < count; i++) {
            const ang = Math.random() * TAU;
            const sp = (0.35 + Math.random() * 0.9) * speed;
            particles.push({
                x, y,
                vx: Math.cos(ang) * sp,
                vy: Math.sin(ang) * sp - 0.4,
                gravity: 0.035,
                life: 1,
                decay: 0.018 + Math.random() * 0.025,
                size: 1.5 + Math.random() * 2.6,
                color: colors[Math.floor(Math.random() * colors.length)],
                rot: Math.random() * TAU,
                vr: (Math.random() - 0.5) * 0.25,
            });
        }
    }

    function spawnConfetti() {
        const { bx, by, board } = view;
        for (let i = 0; i < 90; i++) {
            particles.push({
                x: bx + Math.random() * board,
                y: by + Math.random() * board * 0.4,
                vx: (Math.random() - 0.5) * 2.4,
                vy: -1 - Math.random() * 2.4,
                gravity: 0.055,
                life: 1,
                decay: 0.006 + Math.random() * 0.008,
                size: 2 + Math.random() * 3.4,
                color: ['#ffd166', '#f4a261', '#8ecae6', '#ff6b6b', '#c3f584', '#f1f1f1'][Math.floor(Math.random() * 6)],
                rot: Math.random() * TAU,
                vr: (Math.random() - 0.5) * 0.35,
                confetti: true,
            });
        }
    }

    function drawParticles() {
        for (const p of particles) {
            ctx.save();
            ctx.globalAlpha = Math.max(0, Math.min(1, p.life));
            ctx.fillStyle = p.color;
            ctx.translate(p.x, p.y);
            ctx.rotate(p.rot || 0);
            if (p.confetti) ctx.fillRect(-p.size / 2, -p.size / 4, p.size, p.size / 2);
            else ctx.fillRect(-p.size / 2, -p.size / 2, p.size, p.size);
            ctx.restore();
        }
    }

    // ----- Side panel -----
    let cursorVisible = false;

    function drawSpacedText(text, cx, y, spacing) {
        const chars = [...text];
        const widths = chars.map(ch => ctx.measureText(ch).width);
        let total = widths.reduce((a, b) => a + b, 0) + spacing * (chars.length - 1);
        let x = cx - total / 2;
        for (let i = 0; i < chars.length; i++) {
            ctx.fillText(chars[i], x + widths[i] / 2, y);
            x += widths[i] + spacing;
        }
    }

    function drawDivider(cx, y, halfW) {
        const art = artImages.divider;
        if (art) {
            const dh = Math.min(30, (halfW * 2 * art.height) / art.width);
            ctx.save();
            ctx.globalAlpha = 0.95;
            ctx.drawImage(art, cx - halfW, y - dh / 2, halfW * 2, dh);
            ctx.restore();
            return;
        }
        const grad = ctx.createLinearGradient(cx - halfW, y, cx + halfW, y);
        grad.addColorStop(0, 'rgba(216,180,106,0)');
        grad.addColorStop(0.5, 'rgba(216,180,106,0.7)');
        grad.addColorStop(1, 'rgba(216,180,106,0)');
        ctx.strokeStyle = grad;
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(cx - halfW, y);
        ctx.lineTo(cx + halfW, y);
        ctx.stroke();
        ctx.save();
        ctx.translate(cx, y);
        ctx.rotate(Math.PI / 4);
        ctx.fillStyle = 'rgba(240,210,140,0.8)';
        ctx.fillRect(-2, -2, 4, 4);
        ctx.restore();
    }

    function drawMiniPieces(codes, x, y, maxW, size) {
        let cx = x;
        for (const code of codes) {
            if (cx + size > x + maxW) {
                ctx.fillStyle = 'rgba(200,215,240,0.6)';
                ctx.font = `600 ${Math.max(8, size * 0.45)}px 'Segoe UI', system-ui, sans-serif`;
                ctx.textAlign = 'left';
                ctx.textBaseline = 'middle';
                ctx.fillText('+' + (codes.length - codes.indexOf(code)), cx + 2, y);
                break;
            }
            drawPiece(code, cx + size / 2, y, size);
            cx += size * 0.72;
        }
    }

    function drawPill(rect, label, value, opts = {}) {
        const t = performance.now() / 1000;
        roundRect(ctx, rect.x, rect.y, rect.w, rect.h, 8);
        const grad = ctx.createLinearGradient(rect.x, rect.y, rect.x, rect.y + rect.h);
        const hot = opts.hot;
        grad.addColorStop(0, hot ? 'rgba(255, 210, 110, 0.22)' : 'rgba(90, 120, 170, 0.16)');
        grad.addColorStop(1, hot ? 'rgba(180, 120, 30, 0.12)' : 'rgba(40, 60, 100, 0.10)');
        ctx.fillStyle = grad;
        ctx.fill();
        ctx.strokeStyle = hot ? 'rgba(255, 214, 130, 0.55)' : 'rgba(120, 155, 210, 0.3)';
        ctx.lineWidth = 1;
        ctx.stroke();
        ctx.textBaseline = 'middle';
        ctx.font = `600 ${Math.max(8, rect.h * 0.26)}px 'Segoe UI', system-ui, sans-serif`;
        ctx.textAlign = 'left';
        ctx.fillStyle = 'rgba(150, 180, 220, 0.8)';
        ctx.fillText(label, rect.x + rect.h * 0.4, rect.y + rect.h / 2);
        ctx.textAlign = 'right';
        ctx.fillStyle = hot ? '#ffe2a0' : '#cfe0f8';
        ctx.font = `700 ${Math.max(9, rect.h * 0.3)}px 'Segoe UI', system-ui, sans-serif`;
        ctx.fillText(value, rect.x + rect.w - rect.h * 0.4, rect.y + rect.h / 2);
    }

    function drawPanel(now) {
        const p = view.panel;
        if (!p || p.w < 120) return;
        const t = now / 1000;
        const pad = Math.max(10, Math.min(18, p.w * 0.08));
        const left = p.x + pad;
        const innerW = p.w - pad * 2;
        const cx = p.x + p.w / 2;

        ctx.save();
        roundRect(ctx, p.x, p.y, p.w, p.h, 16);
        const cardGrad = ctx.createLinearGradient(p.x, p.y, p.x + p.w, p.y + p.h);
        cardGrad.addColorStop(0, 'rgba(18, 28, 48, 0.92)');
        cardGrad.addColorStop(1, 'rgba(7, 11, 20, 0.94)');
        ctx.fillStyle = cardGrad;
        ctx.fill();
        ctx.lineWidth = 1.5;
        ctx.strokeStyle = 'rgba(216, 180, 106, 0.55)';
        ctx.stroke();
        roundRect(ctx, p.x + 5, p.y + 5, p.w - 10, p.h - 10, 12);
        ctx.strokeStyle = 'rgba(255, 226, 160, 0.12)';
        ctx.lineWidth = 1;
        ctx.stroke();
        ctx.restore();

        p.hit = {};
        let y = p.y + pad + 16;

        // Painted crest, when the host supplied one.
        const crest = artImages.emblem;
        if (crest && p.h > 380) {
            const crestSize = Math.min(60, p.w * 0.24);
            const ccx = cx;
            const ccy = y + crestSize / 2 - 4;
            ctx.save();
            ctx.beginPath();
            ctx.arc(ccx, ccy, crestSize / 2, 0, TAU);
            ctx.clip();
            ctx.drawImage(crest, ccx - crestSize / 2, ccy - crestSize / 2, crestSize, crestSize);
            ctx.restore();
            ctx.beginPath();
            ctx.arc(ccx, ccy, crestSize / 2 + 1.5, 0, TAU);
            ctx.strokeStyle = 'rgba(216, 180, 106, 0.6)';
            ctx.lineWidth = 1.5;
            ctx.stroke();
            y += crestSize + 12;
        }

        // Title.
        ctx.save();
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.font = `700 ${Math.min(34, p.w * 0.17)}px Georgia, 'Times New Roman', serif`;
        const tg = ctx.createLinearGradient(cx, y - 18, cx, y + 10);
        tg.addColorStop(0, '#fff3cf');
        tg.addColorStop(0.5, '#e8c477');
        tg.addColorStop(1, '#a97a2c');
        ctx.fillStyle = tg;
        ctx.shadowColor = 'rgba(255, 200, 90, 0.45)';
        ctx.shadowBlur = 14;
        ctx.fillText('CHESS', cx, y);
        ctx.shadowBlur = 0;
        ctx.font = `600 ${Math.max(7, p.w * 0.042)}px 'Segoe UI', system-ui, sans-serif`;
        ctx.fillStyle = 'rgba(160, 190, 230, 0.7)';
        drawSpacedText('PACBROWSE ARCADE', cx, y + 18, Math.max(1, p.w * 0.012));
        ctx.restore();
        y += 36;

        drawDivider(cx, y, innerW * 0.42);
        y += 16;

        // Turn card.
        const turnH = Math.max(36, Math.min(46, p.h * 0.075));
        roundRect(ctx, left, y, innerW, turnH, 10);
        ctx.fillStyle = game.turn === 'w' ? 'rgba(240, 224, 180, 0.08)' : 'rgba(120, 170, 255, 0.08)';
        ctx.fill();
        ctx.strokeStyle = game.turn === 'w' ? 'rgba(240, 220, 170, 0.25)' : 'rgba(140, 180, 255, 0.25)';
        ctx.lineWidth = 1;
        ctx.stroke();
        const dotX = left + turnH * 0.5;
        const dotY = y + turnH / 2;
        const dotR = turnH * 0.16;
        const dotGlow = 0.5 + 0.5 * Math.sin(t * 4);
        ctx.save();
        ctx.shadowColor = game.turn === 'w' ? 'rgba(255,230,170,0.9)' : 'rgba(130,180,255,0.9)';
        ctx.shadowBlur = 8 + dotGlow * 8;
        ctx.fillStyle = game.turn === 'w' ? '#f4e8c8' : '#8fb2e8';
        ctx.beginPath();
        ctx.arc(dotX, dotY, dotR, 0, TAU);
        ctx.fill();
        ctx.restore();
        ctx.textAlign = 'left';
        ctx.textBaseline = 'middle';
        ctx.font = `700 ${Math.max(9, turnH * 0.28)}px 'Segoe UI', system-ui, sans-serif`;
        ctx.fillStyle = '#e7eefb';
        let turnText = stateName === 'gameover' ? 'GAME OVER'
            : aiThinking ? 'AI THINKING'
            : inCheck(game) ? 'CHECK!'
            : game.turn === 'w' ? 'YOUR MOVE' : 'AI MOVE';
        if (aiThinking) turnText += '.'.repeat(1 + (Math.floor(t * 3) % 3));
        ctx.fillText(turnText, dotX + dotR + 10, dotY + 0.5);
        y += turnH + 10;

        // AI level pill.
        const pillH = Math.max(26, Math.min(32, p.h * 0.052));
        const aiRect = { x: left, y, w: innerW, h: pillH };
        p.hit.ai = aiRect;
        drawPill(aiRect, 'AI LEVEL', DIFF_NAMES[difficulty - 1].toUpperCase() + '  ▾', { hot: true });
        y += pillH + 7;
        const ngRect = { x: left, y, w: innerW, h: pillH };
        p.hit.newGame = ngRect;
        drawPill(ngRect, 'NEW GAME', 'RESTART  ↻', {});
        y += pillH + 12;

        // Material advantage meter.
        if (y + 30 < p.y + p.h - pad) {
            const missing = materialCaptured();
            const advantage = capturedValue(missing.b) - capturedValue(missing.w);
            const ratio = 0.5 + Math.tanh(advantage / 700) * 0.5;
            const barH = 8;
            roundRect(ctx, left, y, innerW, barH, barH / 2);
            ctx.fillStyle = 'rgba(30, 40, 60, 0.9)';
            ctx.fill();
            const fillW = Math.max(0, Math.min(innerW, innerW * ratio));
            const bg = ctx.createLinearGradient(left, 0, left + innerW, 0);
            bg.addColorStop(0, '#f2e6c4');
            bg.addColorStop(0.5, '#d9b45e');
            bg.addColorStop(1, '#4a5f86');
            ctx.save();
            roundRect(ctx, left, y, innerW, barH, barH / 2);
            ctx.clip();
            ctx.fillStyle = bg;
            ctx.fillRect(left, y, fillW, barH);
            ctx.restore();
            ctx.strokeStyle = 'rgba(160, 190, 230, 0.25)';
            ctx.lineWidth = 1;
            roundRect(ctx, left, y, innerW, barH, barH / 2);
            ctx.stroke();
            // marker
            ctx.fillStyle = 'rgba(255,255,255,0.85)';
            ctx.fillRect(left + innerW / 2 - 1, y - 2, 2, barH + 4);
            ctx.font = `600 ${Math.max(7, p.w * 0.04)}px 'Segoe UI', system-ui, sans-serif`;
            ctx.fillStyle = 'rgba(150, 180, 220, 0.7)';
            ctx.textAlign = 'left';
            ctx.fillText('MATERIAL', left, y - 6 + 1);
            ctx.textAlign = 'right';
            ctx.fillStyle = advantage >= 0 ? '#ffe2a0' : '#9fc2ff';
            ctx.fillText((advantage > 0 ? '+' : '') + advantage, left + innerW, y - 6 + 1);
            y += 22;
        }

        // Captured pieces.
        const miniSize = Math.max(12, Math.min(20, p.w * 0.08));
        const trayH = miniSize + 8;
        const missing = materialCaptured();
        if (y + trayH * 2 + 4 < p.y + p.h - pad) {
            ctx.font = `600 ${Math.max(7, p.w * 0.04)}px 'Segoe UI', system-ui, sans-serif`;
            ctx.textAlign = 'left';
            ctx.textBaseline = 'middle';
            ctx.fillStyle = 'rgba(150, 180, 220, 0.65)';
            ctx.fillText('CAPTURED', left, y + 5);
            y += 14;
            drawMiniPieces(missing.b, left, y + miniSize / 2, innerW, miniSize);
            y += trayH;
            drawMiniPieces(missing.w, left, y + miniSize / 2, innerW, miniSize);
            y += trayH;
        }

        // Move log.
        const rowH = Math.max(13, Math.min(18, p.h * 0.028));
        const logSpace = p.y + p.h - pad - 18 - y;
        if (logSpace > rowH * 2 && history.length) {
            drawDivider(cx, y + 2, innerW * 0.3);
            y += 12;
            const maxRows = Math.floor(logSpace / rowH) - 1;
            const sans = history.map(h => h.san);
            const startPair = Math.max(0, Math.ceil(sans.length / 2) - Math.floor(maxRows / 2));
            ctx.font = `500 ${Math.max(8, rowH * 0.72)}px Georgia, 'Times New Roman', serif`;
            ctx.textBaseline = 'middle';
            for (let row = 0; row < maxRows; row++) {
                const pair = startPair + row;
                const wi = pair * 2;
                if (wi >= sans.length) break;
                const yy = y + row * rowH;
                ctx.textAlign = 'left';
                ctx.fillStyle = 'rgba(140, 165, 200, 0.55)';
                ctx.fillText(`${pair + 1}.`, left, yy);
                ctx.textAlign = 'left';
                ctx.fillStyle = '#e6edf9';
                ctx.fillText(sans[wi] || '', left + 26, yy);
                ctx.fillStyle = '#a9c1e4';
                if (sans[wi + 1]) ctx.fillText(sans[wi + 1], left + 26 + innerW * 0.32, yy);
            }
        }

        // Footer hints.
        ctx.font = `500 ${Math.max(7, p.w * 0.038)}px 'Segoe UI', system-ui, sans-serif`;
        ctx.fillStyle = 'rgba(130, 155, 190, 0.55)';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'alphabetic';
        ctx.fillText('P pause · R restart · D level · U undo · H hint', cx, p.y + p.h - pad * 0.6);
    }

    // ----- Promotion tray -----
    function drawPromotion(now) {
        if (!pendingPromotion) return;
        const { to, options, index } = pendingPromotion;
        const dest = squareRect(to);
        const slot = Math.min(view.sq * 1.15, 78);
        const trayW = slot * 4 + 20;
        const trayH = slot + 40;
        let x = dest.x + dest.w / 2 - trayW / 2;
        let y = dest.y + dest.h / 2 - trayH / 2;
        x = Math.max(view.bx - view.gutter + 4, Math.min(x, view.bx + view.board - trayW - 4));
        y = Math.max(4, Math.min(y, view.h - trayH - 4));

        ctx.save();
        ctx.fillStyle = 'rgba(3,6,12,0.55)';
        ctx.fillRect(0, 0, view.w, view.h);
        ctx.restore();

        roundRect(ctx, x, y, trayW, trayH, 12);
        const grad = ctx.createLinearGradient(x, y, x, y + trayH);
        grad.addColorStop(0, 'rgba(22, 32, 52, 0.98)');
        grad.addColorStop(1, 'rgba(8, 12, 22, 0.98)');
        ctx.fillStyle = grad;
        ctx.fill();
        ctx.strokeStyle = 'rgba(255, 214, 130, 0.7)';
        ctx.lineWidth = 1.5;
        ctx.stroke();

        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.font = `700 ${Math.max(9, slot * 0.2)}px Georgia, 'Times New Roman', serif`;
        ctx.fillStyle = 'rgba(230, 200, 140, 0.9)';
        drawSpacedText('PROMOTE PAWN', x + trayW / 2, y + 14, 1.5);

        pendingPromotion.rects = [];
        options.forEach((code, i) => {
            const sx = x + 10 + i * slot;
            const sy = y + 26;
            const rect = { x: sx, y: sy, w: slot, h: slot };
            pendingPromotion.rects.push(rect);
            const isSel = i === index;
            if (isSel) {
                roundRect(ctx, sx + 2, sy + 2, slot - 4, slot - 4, 8);
                ctx.fillStyle = 'rgba(255, 214, 130, 0.16)';
                ctx.fill();
                ctx.strokeStyle = `rgba(255, 220, 140, ${(0.6 + 0.3 * Math.sin(now / 180)).toFixed(3)})`;
                ctx.lineWidth = 1.5;
                ctx.stroke();
            }
            drawPiece(code, sx + slot / 2, sy + slot / 2, slot * 0.78);
        });
    }

    // ----- Result banner -----
    let resultDetail = '';
    function drawBanner(now) {
        if (stateName !== 'gameover' || !resultKind) return;
        const age = Math.min(1, (now - bannerT0) / 420);
        const ease = 1 - Math.pow(1 - age, 3);
        const bw = Math.min(view.board * 0.9, 420);
        const bh = Math.min(150, Math.max(96, view.board * 0.3));
        const bx = view.bx + view.board / 2 - bw / 2;
        const by = view.by + view.board / 2 - bh / 2;
        ctx.save();
        ctx.globalAlpha = ease;
        ctx.translate(0, (1 - ease) * -18);
        const borderCol = resultKind === 'win' ? 'rgba(255, 214, 120, 0.85)' : resultKind === 'loss' ? 'rgba(255, 110, 130, 0.7)' : 'rgba(140, 180, 255, 0.7)';
        const bannerArt = artImages.victory;
        if (bannerArt) {
            // Cover-crop the painted plaque into the banner rect.
            const destRatio = bw / bh;
            const srcRatio = bannerArt.width / bannerArt.height;
            let sx = 0, sy = 0, sw = bannerArt.width, sh = bannerArt.height;
            if (srcRatio > destRatio) {
                sw = bannerArt.height * destRatio;
                sx = (bannerArt.width - sw) / 2;
            } else {
                sh = bannerArt.width / destRatio;
                sy = (bannerArt.height - sh) / 2;
            }
            ctx.save();
            roundRect(ctx, bx, by, bw, bh, 14);
            ctx.clip();
            ctx.drawImage(bannerArt, sx, sy, sw, sh, bx, by, bw, bh);
            const shade = ctx.createLinearGradient(bx, by, bx, by + bh);
            shade.addColorStop(0, 'rgba(6, 10, 18, 0.42)');
            shade.addColorStop(0.5, 'rgba(6, 10, 18, 0.5)');
            shade.addColorStop(1, 'rgba(6, 10, 18, 0.68)');
            ctx.fillStyle = shade;
            ctx.fillRect(bx, by, bw, bh);
            ctx.restore();
            roundRect(ctx, bx, by, bw, bh, 14);
            ctx.strokeStyle = borderCol;
            ctx.lineWidth = 1.5;
            ctx.stroke();
        } else {
            roundRect(ctx, bx, by, bw, bh, 14);
            const grad = ctx.createLinearGradient(bx, by, bx, by + bh);
            grad.addColorStop(0, 'rgba(18, 28, 48, 0.97)');
            grad.addColorStop(1, 'rgba(6, 10, 18, 0.97)');
            ctx.fillStyle = grad;
            ctx.fill();
            ctx.strokeStyle = borderCol;
            ctx.lineWidth = 1.5;
            ctx.stroke();
        }
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        const title = resultKind === 'win' ? 'CHECKMATE' : resultKind === 'loss' ? 'CHECKMATE' : 'DRAW';
        ctx.font = `700 ${Math.min(32, bw * 0.075)}px Georgia, 'Times New Roman', serif`;
        const tg = ctx.createLinearGradient(bx, by + 20, bx, by + 60);
        if (resultKind === 'win') {
            tg.addColorStop(0, '#fff3cf'); tg.addColorStop(0.5, '#ffd166'); tg.addColorStop(1, '#c98a2c');
        } else if (resultKind === 'loss') {
            tg.addColorStop(0, '#ffe0e6'); tg.addColorStop(0.5, '#ff8fa3'); tg.addColorStop(1, '#b23a4e');
        } else {
            tg.addColorStop(0, '#eaf3ff'); tg.addColorStop(0.5, '#9fc2ff'); tg.addColorStop(1, '#5a7db3');
        }
        ctx.fillStyle = tg;
        ctx.shadowColor = resultKind === 'win' ? 'rgba(255,200,90,0.5)' : 'rgba(0,0,0,0)';
        ctx.shadowBlur = 16;
        ctx.fillText(title, bx + bw / 2, by + bh * 0.3);
        ctx.shadowBlur = 0;
        ctx.font = `600 ${Math.min(15, bw * 0.038)}px 'Segoe UI', system-ui, sans-serif`;
        ctx.fillStyle = resultKind === 'win' ? '#ffe8b0' : resultKind === 'loss' ? '#ffc2cc' : '#cfe0f8';
        ctx.fillText(resultKind === 'win' ? 'You defeated the AI!' : resultKind === 'loss' ? 'The AI got you this time.' : resultDetail, bx + bw / 2, by + bh * 0.52);
        ctx.font = `700 ${Math.min(14, bw * 0.036)}px 'Segoe UI', system-ui, sans-serif`;
        ctx.fillStyle = 'rgba(200, 220, 250, 0.85)';
        ctx.fillText('SCORE ' + finalScore, bx + bw / 2, by + bh * 0.7);
        ctx.font = `500 ${Math.min(12, bw * 0.032)}px 'Segoe UI', system-ui, sans-serif`;
        ctx.fillStyle = 'rgba(150, 175, 210, 0.75)';
        ctx.fillText('Press Enter or tap for a rematch', bx + bw / 2, by + bh * 0.85);
        ctx.restore();
    }

    function draw(now = performance.now()) {
        if (!view.w) return;
        drawBackdrop(now);
        drawBoardFrame();
        drawSquares();
        drawHighlights(now);
        drawPieces(now);
        drawCoords();
        drawParticles();
        drawPromotion(now);
        drawBanner(now);
        if (view.panel) drawPanel(now);
    }

    // ----- Stats helpers -----
    const INITIAL_COUNTS = { 1: 8, 2: 2, 3: 2, 4: 2, 5: 1, 6: 1, 7: 8, 8: 2, 9: 2, 10: 2, 11: 1, 12: 1 };

    function materialCaptured() {
        const counts = {};
        for (const p of game.board) if (p) counts[p] = (counts[p] || 0) + 1;
        const missing = { w: [], b: [] };
        for (let code = 1; code <= 12; code++) {
            const n = (INITIAL_COUNTS[code] || 0) - (counts[code] || 0);
            for (let i = 0; i < n; i++) (code <= 6 ? missing.w : missing.b).push(code);
        }
        missing.w.sort((a, b) => VALUE[TYPE[b]] - VALUE[TYPE[a]]);
        missing.b.sort((a, b) => VALUE[TYPE[b]] - VALUE[TYPE[a]]);
        return missing;
    }

    function capturedValue(codes) {
        return codes.reduce((s, c) => s + (VALUE[TYPE[c]] || 0), 0);
    }

    // ----- HUD -----
    function setHudLabels(names) {
        const els = Array.from(document.querySelectorAll('.active-topbar .hud-label'));
        els.forEach((el, i) => { if (names[i] != null) el.textContent = names[i]; });
    }

    function updateHUD() {
        if (!isMyGame()) return;
        const missing = materialCaptured();
        if (scoreEl) scoreEl.textContent = String(capturedValue(missing.b));
        if (highEl) highEl.textContent = String(highScore);
        if (levelEl) levelEl.textContent = String(difficulty);
        if (livesEl) {
            const col = game.turn === 'w' ? '#f4e8c8' : '#8fb2e8';
            livesEl.innerHTML = `<span style="color:${col};font-weight:700;text-shadow:0 0 8px ${col}">${game.turn === 'w' ? 'YOU' : 'AI'}</span>`;
        }
    }

    // ----- Overlay helpers -----
    let pauseMenuIdx = 0;

    function getVisiblePauseButtons() {
        return [overlayBtn, btnExit].filter(b => b && getComputedStyle(b).display !== 'none');
    }

    function updatePauseMenuSelection() {
        const btns = getVisiblePauseButtons();
        [overlayBtn, btnExit].forEach(b => { if (b) b.classList.remove('menu-selected'); });
        if (stateName === 'paused' && btns.length > 0) {
            pauseMenuIdx = ((pauseMenuIdx % btns.length) + btns.length) % btns.length;
            btns[pauseMenuIdx].classList.add('menu-selected');
        }
    }

    function showOverlay(title, sub, btnText, isPaused = false) {
        if (!overlay || !isMyGame()) return;
        const arcadeOnly = isArcadeOnly();
        if (overlayTitle) overlayTitle.textContent = title;
        if (overlaySub) overlaySub.textContent = sub;
        if (overlayBtn) overlayBtn.textContent = btnText;
        if (pauseSearchForm) pauseSearchForm.classList.toggle('visible', isPaused && !arcadeOnly);
        if (overlaySliders) overlaySliders.style.display = 'none';
        if (btnExit) {
            btnExit.textContent = arcadeOnly ? '💼 Work Mode' : 'Exit Game';
            btnExit.classList.toggle('visible', isPaused);
        }
        if (btnOverlayCustomize) btnOverlayCustomize.classList.toggle('visible', false);
        const overlayTagWrap = document.getElementById('pac-overlay-tag');
        if (overlayTagWrap) overlayTagWrap.classList.toggle('visible', arcadeOnly);
        document.body.classList.add('overlay-open');
        pauseMenuIdx = 0;
        updatePauseMenuSelection();
        overlay.classList.remove('hidden');
    }

    function hideOverlay() {
        document.body.classList.remove('overlay-open');
        if (overlay) overlay.classList.add('hidden');
    }

    // ----- Game flow -----
    function repCount() {
        const k = positionKey(game);
        let n = 0;
        for (const key of positionKeys) if (key === k) n++;
        return n;
    }

    function resetGame(targetState) {
        game = initialState();
        positionKeys = [positionKey(game)];
        history = [];
        selected = -1;
        selectedMoves = [];
        lastMove = null;
        anim = null;
        pendingPromotion = null;
        aiThinking = false;
        aiToken++;
        drag = null;
        hint = null;
        particles = [];
        resultKind = null;
        resultDetail = '';
        scoreSubmitted = false;
        finalScore = 0;
        bannerT0 = 0;
        cursor = 12;
        cursorVisible = false;
        stateName = targetState;
        updateHUD();
    }

    function startNewGame() {
        if (hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) return;
        sfx.ensureCtx();
        document.body.classList.add('game-active');
        hideOverlay();
        resetGame('playing');
        if (btnPause) btnPause.textContent = '⏸ Pause';
        resizeCanvas();
        if (stageWrap) stageWrap.focus();
    }

    function togglePause() {
        if (stateName === 'playing') {
            stateName = 'paused';
            aiToken++;
            aiThinking = false;
            if (btnPause) btnPause.textContent = '▶ Resume';
            showOverlay('PAUSED', 'Press P or Space to resume, or switch games', 'Resume', true);
        } else if (stateName === 'paused') {
            stateName = 'playing';
            if (btnPause) btnPause.textContent = '⏸ Pause';
            hideOverlay();
            if (stageWrap) stageWrap.focus();
            // A pause during the AI's think delay cancels its timer; restart it.
            if (game.turn === 'b' && !anim) scheduleAI();
        }
    }

    function exitToLanding() {
        document.body.classList.remove('chess-active');
        if (isArcadeOnly()) {
            if (stateName === 'playing' || stateName === 'paused') submitFinalScore();
            if (window.ipc && typeof window.ipc.postMessage === 'function') {
                window.ipc.postMessage(JSON.stringify({ type: 'toggle_work_mode' }));
            }
            return;
        }
        if (!hasLanding) return;
        if (stateName === 'playing' || stateName === 'paused') submitFinalScore();
        document.body.classList.remove('game-active');
        hideOverlay();
        resetGame('attract');
        setTimeout(resizeCanvas, 20);
    }

    function submitFinalScore() {
        if (scoreSubmitted) return;
        const missing = materialCaptured();
        const score = stateName === 'gameover' ? finalScore : capturedValue(missing.b);
        if (score <= 0) return;
        scoreSubmitted = true;
        if (window.ipc && typeof window.ipc.postMessage === 'function') {
            window.ipc.postMessage(JSON.stringify({ type: 'chess_score', score, level: difficulty }));
        }
        const ep = window.__PACBROWSE_LB_ENDPOINT;
        const pl = window.__PACBROWSE_PLAYER;
        if (ep && pl && pl.username && pl.player_id) {
            fetch(`${ep}/score`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    game: 'chess',
                    player_id: pl.player_id,
                    username: pl.username,
                    score,
                    level: difficulty,
                }),
            })
                .then(r => (r.ok ? r.json() : null))
                .then(d => {
                    if (d && d.game === 'chess' && Array.isArray(d.leaderboard) && window.__onGlobalLeaderboardUpdated) {
                        window.__onGlobalLeaderboardUpdated(d.leaderboard, 'chess');
                    }
                })
                .catch(() => {});
        }
    }

    function endGame(kind) {
        stateName = 'gameover';
        aiThinking = false;
        aiToken++;
        const playerWon = kind === 'checkmate' && game.turn === 'b';
        const playerLost = kind === 'checkmate' && game.turn === 'w';
        resultKind = playerWon ? 'win' : playerLost ? 'loss' : 'draw';
        resultDetail = kind === 'stalemate' ? 'Stalemate - no legal moves.'
            : kind === 'draw-fifty' ? 'Draw by the fifty-move rule.'
            : kind === 'draw-repetition' ? 'Draw by threefold repetition.'
            : kind === 'draw-material' ? 'Draw by insufficient material.'
            : 'A hard-fought draw.';
        const missing = materialCaptured();
        const points = capturedValue(missing.b);
        const bonus = playerWon ? 500 + difficulty * 250 : resultKind === 'draw' ? 200 : 0;
        finalScore = points + bonus;
        bannerT0 = performance.now();
        if (finalScore > highScore) {
            highScore = finalScore;
            try { localStorage.setItem('pacbrowse_chess_high', String(highScore)); } catch (_) {}
        }
        if (resultKind === 'win') { sfx.win(); spawnConfetti(); }
        else if (resultKind === 'loss') sfx.lose();
        else sfx.draw();
        submitFinalScore();
        updateHUD();
    }

    function afterMove(byAI) {
        const st = status(game, repCount());
        if (st !== 'ongoing') {
            endGame(st);
            return;
        }
        if (inCheck(game)) {
            sfx.check();
            const ks = kingSquare(game.board, game.turn);
            if (ks >= 0) {
                const c = squareCenter(ks);
                spawnParticles(c.x, c.y, ['#ff4d6d', '#ffb3c1', '#ffd166'], 14, 2.6);
            }
        }
        if (!byAI) scheduleAI();
    }

    function scheduleAI() {
        if (stateName !== 'playing') return;
        aiThinking = true;
        const token = ++aiToken;
        updateHUD();
        setTimeout(() => {
            if (token !== aiToken || stateName !== 'playing') return;
            const m = bestMove(game, difficulty, new Set(positionKeys));
            aiThinking = false;
            if (m) applyMove(m, true);
        }, 280 + Math.random() * 240);
    }

    function applyMove(m, byAI = false) {
        const san = moveToSan(game, m);
        history.push({ before: game, move: m, san, keysLength: positionKeys.length });
        const next = makeMove(game, m);
        game = next;
        positionKeys.push(positionKey(game));
        lastMove = { from: m.from, to: m.to };
        selected = -1;
        selectedMoves = [];
        hint = null;
        const me = colorOf(m.piece);
        anim = {
            from: m.from,
            to: m.to,
            piece: m.piece,
            captured: m.captured,
            capturedSquare: m.flags === 'ep' ? m.to - (me === 'w' ? 8 : -8) : m.to,
            rook: m.flags === 'castle-k'
                ? { from: me === 'w' ? 7 : 63, to: me === 'w' ? 5 : 61, piece: me === 'w' ? W_R : B_R }
                : m.flags === 'castle-q'
                    ? { from: me === 'w' ? 0 : 56, to: me === 'w' ? 3 : 59, piece: me === 'w' ? W_R : B_R }
                    : null,
            t0: performance.now(),
            dur: byAI ? 220 : 170,
            onDone: () => afterMove(byAI),
        };
        const target = squareCenter(m.to);
        if (m.captured) {
            sfx.capture();
            spawnParticles(target.x, target.y, ['#ffd166', '#ff8fa3', '#f4f1de', '#8ecae6'], 18, 3.4);
        } else if (m.flags === 'castle-k' || m.flags === 'castle-q') {
            sfx.castle();
        } else {
            sfx.move();
        }
        if (m.promo) sfx.promote();
        updateHUD();
    }

    function attemptMove(from, to) {
        if (stateName !== 'playing' || anim || aiThinking || game.turn !== 'w') return false;
        const candidates = legalMoves(game).filter(m => m.from === from && m.to === to);
        if (!candidates.length) {
            sfx.illegal();
            return false;
        }
        if (candidates.length > 1 && candidates[0].promo) {
            pendingPromotion = { from, to, options: candidates.map(m => m.promo), moves: candidates, index: 0, rects: [] };
            sfx.select();
            return true;
        }
        applyMove(candidates[0], false);
        return true;
    }

    function confirmPromotion(code) {
        const pp = pendingPromotion;
        if (!pp) return;
        pendingPromotion = null;
        const m = pp.moves.find(x => x.promo === code);
        if (m) applyMove(m, false);
    }

    function onSquare(sq) {
        if (sq < 0) {
            selected = -1;
            selectedMoves = [];
            return;
        }
        cursor = sq;
        cursorVisible = false;
        if (stateName === 'attract' || stateName === 'gameover') {
            startNewGame();
            return;
        }
        if (stateName !== 'playing' || anim || aiThinking || pendingPromotion) return;
        if (game.turn !== 'w') return;
        if (selected >= 0 && sq !== selected) {
            if (selectedMoves.some(m => m.to === sq)) {
                attemptMove(selected, sq);
                return;
            }
        }
        const code = game.board[sq];
        if (code && colorOf(code) === 'w') {
            selected = sq;
            selectedMoves = legalMoves(game).filter(m => m.from === sq);
            sfx.select();
        } else if (selected >= 0) {
            selected = -1;
            selectedMoves = [];
            sfx.illegal();
        }
    }

    function undo() {
        if (stateName !== 'playing' || anim || pendingPromotion) return;
        if (!history.length) return;
        aiToken++;
        aiThinking = false;
        const pops = game.turn === 'w' && history.length >= 2 ? 2 : 1;
        let restored = null;
        for (let i = 0; i < pops; i++) restored = history.pop();
        game = restored.before;
        positionKeys.length = restored.keysLength;
        selected = -1;
        selectedMoves = [];
        const last = history[history.length - 1];
        lastMove = last ? { from: last.move.from, to: last.move.to } : null;
        hint = null;
        sfx.select();
        updateHUD();
    }

    function showHint() {
        if (stateName !== 'playing' || game.turn !== 'w' || anim || aiThinking) return;
        const m = bestMove(game, 3);
        if (m) hint = { from: m.from, to: m.to, t0: performance.now() };
    }

    function cycleDifficulty() {
        difficulty = (difficulty % 3) + 1;
        try { localStorage.setItem('pacbrowse_chess_level', String(difficulty)); } catch (_) {}
        sfx.select();
        updateHUD();
    }

    function nudgeCursor(dir) {
        cursorVisible = true;
        let f = cursor & 7, r = cursor >> 3;
        if (dir === 'up') r++;
        if (dir === 'down') r--;
        if (dir === 'left') f--;
        if (dir === 'right') f++;
        cursor = Math.max(0, Math.min(7, r)) * 8 + Math.max(0, Math.min(7, f));
    }

    // ----- Keyboard -----
    window.addEventListener('keydown', (e) => {
        if (!isMyGame()) return;
        if (hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) return;
        const activeTag = document.activeElement && document.activeElement.tagName;
        if (activeTag === 'INPUT' || activeTag === 'TEXTAREA') {
            if (stateName === 'paused' && (e.key === 'Escape' || e.key === 'ArrowDown')) {
                e.preventDefault();
                document.activeElement.blur();
                if (stageWrap) stageWrap.focus();
                updatePauseMenuSelection();
            }
            return;
        }

        if (pendingPromotion) {
            const opts = pendingPromotion.options;
            if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
                e.preventDefault();
                pendingPromotion.index = (pendingPromotion.index + opts.length - 1) % opts.length;
                sfx.select();
                return;
            }
            if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
                e.preventDefault();
                pendingPromotion.index = (pendingPromotion.index + 1) % opts.length;
                sfx.select();
                return;
            }
            if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                confirmPromotion(opts[pendingPromotion.index]);
                return;
            }
            if (e.key === 'Escape') {
                e.preventDefault();
                pendingPromotion = null;
                return;
            }
            if (/^[1-4]$/.test(e.key)) {
                e.preventDefault();
                confirmPromotion(opts[Number(e.key) - 1]);
                return;
            }
        }

        if (stateName === 'paused') {
            if (e.key === 'ArrowUp') {
                e.preventDefault();
                const inp = document.getElementById('pause-search-input');
                if (inp && getComputedStyle(inp).display !== 'none') {
                    inp.focus();
                    inp.select();
                }
                return;
            }
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowDown') {
                e.preventDefault();
                const btns = getVisiblePauseButtons();
                if (btns.length > 1) {
                    const delta = e.key === 'ArrowLeft' ? -1 : 1;
                    pauseMenuIdx = (pauseMenuIdx + delta + btns.length) % btns.length;
                    updatePauseMenuSelection();
                }
                return;
            }
            if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                const btns = getVisiblePauseButtons();
                const activeBtn = btns[pauseMenuIdx] || overlayBtn;
                if (activeBtn === btnExit) exitToLanding();
                else togglePause();
                return;
            }
            if (e.key === 'Escape' || e.key === 'p' || e.key === 'P') {
                e.preventDefault();
                togglePause();
                return;
            }
            return;
        }

        if (stateName === 'attract' || stateName === 'gameover') {
            if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                startNewGame();
                return;
            }
            if (e.key === 'd' || e.key === 'D') cycleDifficulty();
            return;
        }

        if (e.key === 'ArrowUp' || e.key === 'ArrowDown' || e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
            e.preventDefault();
            nudgeCursor({ ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right' }[e.key]);
            return;
        }
        if (e.key === 'Enter' || e.key === ' ') {
            if (cursorVisible) {
                e.preventDefault();
                onSquare(cursor);
                cursorVisible = true;
            }
            return;
        }
        if (e.key === 'Escape') {
            e.preventDefault();
            if (selected >= 0) {
                selected = -1;
                selectedMoves = [];
            } else {
                togglePause();
            }
            return;
        }
        if (e.key === 'p' || e.key === 'P') { e.preventDefault(); togglePause(); return; }
        if (e.key === 'r' || e.key === 'R') { e.preventDefault(); startNewGame(); return; }
        if (e.key === 'd' || e.key === 'D') { e.preventDefault(); cycleDifficulty(); return; }
        if (e.key === 'u' || e.key === 'U') { e.preventDefault(); undo(); return; }
        if (e.key === 'h' || e.key === 'H') { e.preventDefault(); showHint(); return; }
    }, true);

    // ----- Pointer -----
    function canvasPoint(e) {
        const rect = canvas.getBoundingClientRect();
        return {
            x: (e.clientX - rect.left) * (view.w / Math.max(1, rect.width)),
            y: (e.clientY - rect.top) * (view.h / Math.max(1, rect.height)),
        };
    }

    function hitRect(r, pt) {
        return !!r && pt.x >= r.x && pt.x <= r.x + r.w && pt.y >= r.y && pt.y <= r.y + r.h;
    }

    canvas.addEventListener('pointerdown', (e) => {
        if (!isMyGame()) return;
        const pt = canvasPoint(e);
        if (e.button === 2) {
            selected = -1;
            selectedMoves = [];
            return;
        }
        if (pendingPromotion) {
            const rects = pendingPromotion.rects || [];
            for (let i = 0; i < rects.length; i++) {
                if (hitRect(rects[i], pt)) {
                    confirmPromotion(pendingPromotion.options[i]);
                    return;
                }
            }
            return;
        }
        if (view.panel) {
            if (hitRect(view.panel.hit.ai, pt)) { cycleDifficulty(); return; }
            if (hitRect(view.panel.hit.newGame, pt)) { startNewGame(); return; }
        }
        const sq = squareAt(pt.x, pt.y);
        if (sq < 0) {
            if (stateName === 'attract' || stateName === 'gameover') startNewGame();
            return;
        }
        if (stateName === 'attract' || stateName === 'gameover') {
            startNewGame();
            return;
        }
        if (stateName !== 'playing' || anim || aiThinking || game.turn !== 'w') return;
        const code = game.board[sq];
        if (code && colorOf(code) === 'w') {
            drag = { from: sq, piece: code, x: pt.x, y: pt.y, moved: false, pointerId: e.pointerId };
            try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
            if (selected !== sq) {
                selected = sq;
                selectedMoves = legalMoves(game).filter(m => m.from === sq);
                sfx.select();
            }
        } else {
            onSquare(sq);
        }
        e.preventDefault();
    });

    canvas.addEventListener('pointermove', (e) => {
        if (!isMyGame()) return;
        const pt = canvasPoint(e);
        hoverSquare = squareAt(pt.x, pt.y);
        if (drag && e.pointerId === drag.pointerId) {
            if (Math.hypot(pt.x - drag.x, pt.y - drag.y) > 3) drag.moved = true;
            drag.x = pt.x;
            drag.y = pt.y;
        }
    });

    function endDrag(e) {
        if (!drag || (e && e.pointerId !== drag.pointerId)) return;
        const d = drag;
        drag = null;
        if (!e) return;
        const pt = canvasPoint(e);
        const sq = squareAt(pt.x, pt.y);
        if (sq >= 0 && sq !== d.from) onSquare(sq);
    }
    canvas.addEventListener('pointerup', endDrag);
    canvas.addEventListener('pointercancel', () => { drag = null; });
    canvas.addEventListener('pointerleave', () => { hoverSquare = -1; });
    canvas.addEventListener('contextmenu', (e) => { if (isMyGame()) e.preventDefault(); });

    // On-page D-pad buttons drive the board cursor.
    document.querySelectorAll('[data-dir]').forEach(btn => {
        btn.addEventListener('pointerdown', (e) => {
            if (!isMyGame() || stateName !== 'playing') return;
            e.preventDefault();
            nudgeCursor(btn.getAttribute('data-dir'));
        });
    });

    if (stageWrap) {
        stageWrap.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            stageWrap.focus();
            if (isArcadeOnly() && e.target && e.target.closest && e.target.closest('.pacman-overlay')) return;
            if (stateName === 'attract' || stateName === 'gameover') startNewGame();
        });
    }

    if (launchPlayBtn) {
        launchPlayBtn.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            e.stopPropagation();
            startNewGame();
        });
    }
    if (overlayBtn) {
        overlayBtn.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            e.stopPropagation();
            if (stateName === 'paused') togglePause();
            else startNewGame();
        });
    }
    if (btnPause) btnPause.addEventListener('click', () => { if (isMyGame()) togglePause(); });
    if (btnRestart) btnRestart.addEventListener('click', () => { if (isMyGame()) startNewGame(); });
    if (btnExit) {
        btnExit.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            e.stopPropagation();
            exitToLanding();
        });
    }

    // ----- Work mode / visibility -----
    const prevSetWorkMode = window.__setPacWorkMode;
    window.__setPacWorkMode = function (on) {
        if (typeof prevSetWorkMode === 'function') prevSetWorkMode(on);
        if (!hasLanding || isArcadeOnly() || !isMyGame()) return;
        if (on) {
            if (document.body.classList.contains('game-active')) exitToLanding();
            stopLoop();
        } else {
            resizeCanvas();
            sfx.ensureCtx();
            ensureLoop();
        }
    };

    document.addEventListener('visibilitychange', () => {
        if (!document.hidden && isMyGame() && !(hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode)) {
            ensureLoop();
        }
    });

    // ----- Public API used by the arcade tab switcher -----
    window.__pacbrowseChessApi = {
        startNewGame,
        togglePause,
        exitToLanding,
        resizeCanvas,
        updateHUD,
        stopForSwitch() {
            document.body.classList.remove('chess-active');
            aiToken++;
            aiThinking = false;
            resetGame('attract');
            hideOverlay();
            document.body.classList.remove('game-active');
            stopLoop();
            setHudLabels(['Score', 'High', 'Lvl', 'Lives']);
            if (overlaySliders) overlaySliders.style.display = '';
        },
        activate() {
            document.body.classList.add('chess-active');
            setHudLabels(['Score', 'Best', 'AI', 'Turn']);
            resizeCanvas();
            updateHUD();
            if (isArcadeOnly()) {
                showOverlay('CHESS', 'Tap Play or press Enter to begin', '▶ Play', false);
            }
            document.body.classList.add('game-active');
            ensureLoop();
            setTimeout(resizeCanvas, 20);
        },
    };

    resetGame('attract');
    if (isMyGame()) {
        window.__pacbrowseChessApi.activate();
    }
})();
