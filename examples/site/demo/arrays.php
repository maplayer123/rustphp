<?php
$tools = ["lexer", "parser", "interpreter", "bytecode VM"];
echo '<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Array example</title></head><body>';
echo '<h1>Parts of RustPHP</h1><ul>';
foreach ($tools as $tool) {
    echo '<li>' . htmlspecialchars($tool) . '</li>';
}
echo '</ul><p><a href="/examples">Back to examples</a></p>';
echo '</body></html>';