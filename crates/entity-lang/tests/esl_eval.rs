use std::collections::BTreeMap;

use entity_lang::{
    parse_esl, EslBinaryOp, EslDomain, EslEvalError, EslEvaluator, EslExpression, EslOperation,
    EslValue,
};

fn expression(value: &str) -> EslExpression {
    let source = format!("@version 2;\n@domain stats;\nentity {{ x: {value}; }}\n");
    let sheet = parse_esl(&source).expect("expressão ESL v2 válida");
    let declaration = &sheet
        .rules(EslDomain::Stats)
        .next()
        .expect("regra")
        .declarations[0];
    match &declaration.value {
        EslValue::Expression(expression) => expression.clone(),
        other => panic!("esperava expressão, obtido {other:?}"),
    }
}

fn evaluate(value: &str) -> Result<EslValue, EslEvalError> {
    let variables = BTreeMap::new();
    EslEvaluator::new(&variables).evaluate(&expression(value))
}

fn evaluate_with(
    value: &str,
    variables: &BTreeMap<String, EslValue>,
) -> Result<EslValue, EslEvalError> {
    EslEvaluator::new(variables).evaluate(&expression(value))
}

#[test]
fn evaluates_arithmetic_precedence_parentheses_and_unary() {
    assert_eq!(evaluate("calc(1 + 2 * 3)"), Ok(EslValue::Number(7.0)));
    assert_eq!(evaluate("calc((1 + 2) * 3)"), Ok(EslValue::Number(9.0)));
    assert_eq!(evaluate("calc(-2 * 3)"), Ok(EslValue::Number(-6.0)));
    assert_eq!(evaluate("calc(+2)"), Ok(EslValue::Number(2.0)));
    assert_eq!(evaluate("calc(10 / 4)"), Ok(EslValue::Number(2.5)));
    assert_eq!(evaluate("calc(10 - 2 - 3)"), Ok(EslValue::Number(5.0)));
}

#[test]
fn evaluates_units_percentages_and_compatible_arithmetic() {
    assert_eq!(evaluate("calc(100% - 10%)"), Ok(EslValue::Percentage(90.0)));
    assert_eq!(evaluate("calc(50% / 2)"), Ok(EslValue::Percentage(25.0)));
    assert_eq!(evaluate("calc(2 * 50%)"), Ok(EslValue::Percentage(100.0)));
    assert_eq!(
        evaluate("calc(4.5 units/s + 2 units/s)"),
        Ok(EslValue::Unit {
            value: 6.5,
            unit: "units/s".to_string(),
        })
    );
    assert_eq!(
        evaluate("calc(10px / 2)"),
        Ok(EslValue::Unit {
            value: 5.0,
            unit: "px".to_string(),
        })
    );
    assert_eq!(evaluate("calc(10px / 2px)"), Ok(EslValue::Number(5.0)));
}

#[test]
fn clamps_numbers_percentages_and_units() {
    assert_eq!(evaluate("clamp(0, 150, 100)"), Ok(EslValue::Number(100.0)));
    assert_eq!(evaluate("clamp(0, -5, 100)"), Ok(EslValue::Number(0.0)));
    assert_eq!(
        evaluate("clamp(0%, 50%, 100%)"),
        Ok(EslValue::Percentage(50.0))
    );
    assert_eq!(
        evaluate("clamp(1px, 3px, 10px)"),
        Ok(EslValue::Unit {
            value: 3.0,
            unit: "px".to_string(),
        })
    );
    assert_eq!(
        evaluate("clamp(10, 5, 0)"),
        Ok(EslValue::Number(10.0)),
        "min vence quando min > max, como em CSS"
    );
    assert_eq!(evaluate("clamp(-0, -0, 0)"), Ok(EslValue::Number(0.0)));
}

#[test]
fn resolves_variable_chains_and_keeps_non_numeric_values() {
    let mut variables = BTreeMap::new();
    variables.insert("--base".to_string(), EslValue::Number(10.0));
    variables.insert(
        "--double".to_string(),
        EslValue::Expression(expression("calc(var(--base) * 2)")),
    );
    variables.insert(
        "--label".to_string(),
        EslValue::String("#ffcc00".to_string()),
    );

    assert_eq!(
        evaluate_with("calc(var(--base) + var(--double))", &variables),
        Ok(EslValue::Number(30.0))
    );
    assert_eq!(
        evaluate_with("var(--label)", &variables),
        Ok(EslValue::String("#ffcc00".to_string()))
    );
}

#[test]
fn detects_variable_cycles_with_the_chain() {
    let mut variables = BTreeMap::new();
    variables.insert(
        "--a".to_string(),
        EslValue::Expression(expression("var(--b)")),
    );
    variables.insert(
        "--b".to_string(),
        EslValue::Expression(expression("var(--a)")),
    );

    let error = evaluate_with("var(--a)", &variables).expect_err("ciclo");
    assert_eq!(
        error,
        EslEvalError::Cycle {
            chain: vec!["--a".to_string(), "--b".to_string(), "--a".to_string()],
        }
    );
    assert!(error.to_string().contains("ciclo de custom properties"));

    let mut self_cycle = BTreeMap::new();
    self_cycle.insert(
        "--self".to_string(),
        EslValue::Expression(expression("var(--self)")),
    );
    assert_eq!(
        evaluate_with("var(--self)", &self_cycle),
        Err(EslEvalError::Cycle {
            chain: vec!["--self".to_string(), "--self".to_string()],
        })
    );
}

#[test]
fn enforces_the_configured_max_depth() {
    let variables = BTreeMap::new();
    let evaluator = EslEvaluator::new(&variables).with_max_depth(3);
    assert_eq!(evaluator.max_depth(), 3);

    assert_eq!(
        evaluator.evaluate(&expression("calc(calc(1))")),
        Ok(EslValue::Number(1.0))
    );
    assert_eq!(
        evaluator.evaluate(&expression("calc(calc(calc(1)))")),
        Err(EslEvalError::DepthExceeded { limit: 3 })
    );
}

#[test]
fn depth_limit_applies_to_variable_chains() {
    let mut variables = BTreeMap::new();
    variables.insert(
        "--a".to_string(),
        EslValue::Expression(expression("var(--b)")),
    );
    variables.insert(
        "--b".to_string(),
        EslValue::Expression(expression("var(--c)")),
    );
    variables.insert("--c".to_string(), EslValue::Number(1.0));

    assert_eq!(
        EslEvaluator::new(&variables)
            .with_max_depth(2)
            .evaluate(&expression("var(--a)")),
        Err(EslEvalError::DepthExceeded { limit: 2 })
    );
    assert_eq!(
        EslEvaluator::new(&variables).evaluate(&expression("var(--a)")),
        Ok(EslValue::Number(1.0))
    );
}

#[test]
fn zero_max_depth_rejects_even_literals() {
    let variables = BTreeMap::new();
    let evaluator = EslEvaluator::new(&variables).with_max_depth(0);
    assert_eq!(
        evaluator.evaluate(&EslExpression::Number(1.0)),
        Err(EslEvalError::DepthExceeded { limit: 0 })
    );
}

#[test]
fn rejects_non_finite_literals_and_results() {
    let variables = BTreeMap::new();
    let evaluator = EslEvaluator::new(&variables);
    assert_eq!(
        evaluator.evaluate(&EslExpression::Number(f32::INFINITY)),
        Err(EslEvalError::NonFinite)
    );

    let overflow = EslExpression::Binary {
        op: EslBinaryOp::Multiply,
        left: Box::new(EslExpression::Number(f32::MAX)),
        right: Box::new(EslExpression::Number(2.0)),
    };
    assert_eq!(evaluator.evaluate(&overflow), Err(EslEvalError::NonFinite));
}

#[test]
fn normalizes_negative_zero_results() {
    let variables = BTreeMap::new();
    let evaluator = EslEvaluator::new(&variables);
    for source in ["calc(0 * -1)", "calc(-0)"] {
        let value = evaluator
            .evaluate(&expression(source))
            .expect("zero normalizado");
        match value {
            EslValue::Number(value) => assert_eq!(value.to_bits(), 0, "{source}"),
            other => panic!("esperava número, obtido {other:?}"),
        }
    }
}

#[test]
fn reports_missing_and_invalid_variables() {
    let variables = BTreeMap::new();
    assert_eq!(
        evaluate_with("var(--missing)", &variables),
        Err(EslEvalError::VariableNotFound {
            name: "--missing".to_string(),
        })
    );

    let mut modifiers = BTreeMap::new();
    modifiers.insert("--boost".to_string(), EslValue::Add(2.0));
    assert_eq!(
        evaluate_with("var(--boost)", &modifiers),
        Err(EslEvalError::InvalidVariable {
            name: "--boost".to_string(),
        })
    );
}

#[test]
fn reports_division_by_zero_and_incompatible_operands() {
    assert_eq!(evaluate("calc(1 / 0)"), Err(EslEvalError::DivisionByZero));
    assert_eq!(
        evaluate("calc(1px / 0px)"),
        Err(EslEvalError::DivisionByZero)
    );
    assert_eq!(
        evaluate("calc(1px + 1)"),
        Err(EslEvalError::IncompatibleOperands {
            operation: EslOperation::Add,
            left: "unidade 'px'".to_string(),
            right: "número".to_string(),
        })
    );
    assert!(matches!(
        evaluate("calc(1px * 1px)"),
        Err(EslEvalError::IncompatibleOperands {
            operation: EslOperation::Multiply,
            ..
        })
    ));
    assert!(matches!(
        evaluate("clamp(1px, 2, 3px)"),
        Err(EslEvalError::IncompatibleClamp { .. })
    ));
    assert!(matches!(
        evaluate("clamp(0, 50%, 100)"),
        Err(EslEvalError::IncompatibleClamp { .. })
    ));
}

#[test]
fn reports_non_numeric_operands() {
    let mut variables = BTreeMap::new();
    variables.insert("--label".to_string(), EslValue::String("Hero".to_string()));

    assert!(matches!(
        evaluate_with("calc(var(--label) + 1)", &variables),
        Err(EslEvalError::NotNumeric {
            operation: EslOperation::Add,
            ..
        })
    ));
    assert!(matches!(
        evaluate_with("calc(-var(--label))", &variables),
        Err(EslEvalError::NotNumeric {
            operation: EslOperation::Negate,
            ..
        })
    ));
    assert!(matches!(
        evaluate_with("calc(var(--label))", &variables),
        Err(EslEvalError::NotNumeric {
            operation: EslOperation::Calc,
            ..
        })
    ));
}

#[test]
fn evaluation_is_deterministic_for_the_same_input() {
    let mut variables = BTreeMap::new();
    variables.insert("--base".to_string(), EslValue::Number(4.0));
    let expression = expression("calc((1 + 2) * (3 + 4) - var(--base))");

    let first = EslEvaluator::new(&variables).evaluate(&expression);
    for _ in 0..10 {
        assert_eq!(EslEvaluator::new(&variables).evaluate(&expression), first);
    }
    assert_eq!(first, Ok(EslValue::Number(17.0)));
}
