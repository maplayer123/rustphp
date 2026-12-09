<?php
$score = 42;
if ($score >= 40 && $score < 50) {
    echo "Passed: ", $score, PHP_EOL;
} else {
    echo "Try again", PHP_EOL;
}
if (!$score == 0) {
    echo "Score is non-zero", PHP_EOL;
}