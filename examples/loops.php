<?php
// RustPHP loop support smoke test
$i = 0;
while ($i < 3) {
    echo 'while: ', $i, PHP_EOL;
    $i = $i + 1;
}

for ($j = 1; $j <= 5; $j = $j + 1) {
    echo 'for: ', $j, PHP_EOL;
}