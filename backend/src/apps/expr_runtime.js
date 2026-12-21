/*!
 * jsep v1.6.0 (https://github.com/EricSmekens/jsep)
 * MIT License
 * Copyright (c) 2013 Stephen Oney, https://ericsmekens.github.io/jsep/
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in
 * all copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
 * THE SOFTWARE.
 */
var jsep=function(){"use strict";class e{static get version(){return"1.6.0"}static toString(){return"JavaScript Expression Parser (JSEP) v"+e.version}static addUnaryOp(t){return e.max_unop_len=Math.max(t.length,e.max_unop_len),e.unary_ops[t]=1,e}static addBinaryOp(t,r,i){return e.max_binop_len=Math.max(t.length,e.max_binop_len),e.binary_ops[t]=r,i?e.right_associative.add(t):e.right_associative.delete(t),e}static addIdentifierChar(t){return e.additional_identifier_chars.add(t),e}static addLiteral(t,r){return e.literals[t]=r,e}static removeUnaryOp(t){return delete e.unary_ops[t],t.length===e.max_unop_len&&(e.max_unop_len=e.getMaxKeyLen(e.unary_ops)),e}static removeAllUnaryOps(){return e.unary_ops={},e.max_unop_len=0,e}static removeIdentifierChar(t){return e.additional_identifier_chars.delete(t),e}static removeBinaryOp(t){return delete e.binary_ops[t],t.length===e.max_binop_len&&(e.max_binop_len=e.getMaxKeyLen(e.binary_ops)),e.right_associative.delete(t),e}static removeAllBinaryOps(){return e.binary_ops={},e.max_binop_len=0,e}static removeLiteral(t){return delete e.literals[t],e}static removeAllLiterals(){return e.literals={},e}get char(){return this.expr.charAt(this.index)}get code(){return this.expr.charCodeAt(this.index)}constructor(e){this.expr=e,this.index=0}static parse(t){return new e(t).parse()}static getMaxKeyLen(e){return Math.max(0,...Object.keys(e).map(e=>e.length))}static isDecimalDigit(e){return e>=48&&e<=57}static binaryPrecedence(t){return e.binary_ops[t]||0}static isIdentifierStart(t){return t>=65&&t<=90||t>=97&&t<=122||t>=128&&!e.binary_ops[String.fromCharCode(t)]||e.additional_identifier_chars.has(String.fromCharCode(t))}static isIdentifierPart(t){return e.isIdentifierStart(t)||e.isDecimalDigit(t)}throwError(e){const t=new Error(e+" at character "+this.index);throw t.index=this.index,t.description=e,t}runHook(t,r){if(e.hooks[t]){const i={context:this,node:r};return e.hooks.run(t,i),i.node}return r}searchHook(t){if(e.hooks[t]){const r={context:this};return e.hooks[t].find(function(e){return e.call(r.context,r),r.node}),r.node}}gobbleSpaces(){let t=this.code;for(;t===e.SPACE_CODE||t===e.TAB_CODE||t===e.LF_CODE||t===e.CR_CODE;)t=this.expr.charCodeAt(++this.index);this.runHook("gobble-spaces")}parse(){this.runHook("before-all");const t=this.gobbleExpressions(),r=1===t.length?t[0]:{type:e.COMPOUND,body:t};return this.runHook("after-all",r)}gobbleExpressions(t){let r,i,s=[];for(;this.index<this.expr.length;)if(r=this.code,r===e.SEMCOL_CODE||r===e.COMMA_CODE)this.index++;else if(i=this.gobbleExpression())s.push(i);else if(this.index<this.expr.length){if(r===t)break;this.throwError('Unexpected "'+this.char+'"')}return s}gobbleExpression(){const e=this.searchHook("gobble-expression")||this.gobbleBinaryExpression();return this.gobbleSpaces(),this.runHook("after-expression",e)}gobbleBinaryOp(){this.gobbleSpaces();let t=this.expr.substr(this.index,e.max_binop_len),r=t.length;for(;r>0;){if(e.binary_ops.hasOwnProperty(t)&&(!e.isIdentifierStart(this.code)||this.index+t.length<this.expr.length&&!e.isIdentifierPart(this.expr.charCodeAt(this.index+t.length))))return this.index+=r,t;t=t.substr(0,--r)}return!1}gobbleBinaryExpression(){let t,r,i,s,n,o,h,a,l;if(o=this.gobbleToken(),!o)return o;if(r=this.gobbleBinaryOp(),!r)return o;for(n={value:r,prec:e.binaryPrecedence(r),right_a:e.right_associative.has(r)},h=this.gobbleToken(),h||this.throwError("Expected expression after "+r),s=[o,n,h];r=this.gobbleBinaryOp();){if(i=e.binaryPrecedence(r),0===i){this.index-=r.length;break}n={value:r,prec:i,right_a:e.right_associative.has(r)},l=r;const a=e=>n.right_a&&e.right_a?i>e.prec:i<=e.prec;for(;s.length>2&&a(s[s.length-2]);)h=s.pop(),r=s.pop().value,o=s.pop(),t={type:e.BINARY_EXP,operator:r,left:o,right:h},s.push(t);t=this.gobbleToken(),t||this.throwError("Expected expression after "+l),s.push(n,t)}for(a=s.length-1,t=s[a];a>1;)t={type:e.BINARY_EXP,operator:s[a-1].value,left:s[a-2],right:t},a-=2;return t}gobbleToken(){let t,r,i,s;if(this.gobbleSpaces(),s=this.searchHook("gobble-token"),s)return this.runHook("after-token",s);if(t=this.code,e.isDecimalDigit(t)||t===e.PERIOD_CODE)return this.gobbleNumericLiteral();if(t===e.SQUOTE_CODE||t===e.DQUOTE_CODE)s=this.gobbleStringLiteral();else if(t===e.OBRACK_CODE)s=this.gobbleArray();else{for(r=this.expr.substr(this.index,e.max_unop_len),i=r.length;i>0;){if(e.unary_ops.hasOwnProperty(r)&&(!e.isIdentifierStart(this.code)||this.index+r.length<this.expr.length&&!e.isIdentifierPart(this.expr.charCodeAt(this.index+r.length)))){this.index+=i;const t=this.gobbleToken();return t||this.throwError("missing unaryOp argument"),this.runHook("after-token",{type:e.UNARY_EXP,operator:r,argument:t,prefix:!0})}r=r.substr(0,--i)}e.isIdentifierStart(t)?(s=this.gobbleIdentifier(),e.literals.hasOwnProperty(s.name)?s={type:e.LITERAL,value:e.literals[s.name],raw:s.name}:s.name===e.this_str&&(s={type:e.THIS_EXP})):t===e.OPAREN_CODE&&(s=this.gobbleGroup())}return s?(s=this.gobbleTokenProperty(s),this.runHook("after-token",s)):this.runHook("after-token",!1)}gobbleTokenProperty(t){this.gobbleSpaces();let r=this.code;for(;r===e.PERIOD_CODE||r===e.OBRACK_CODE||r===e.OPAREN_CODE||r===e.QUMARK_CODE;){let i;if(r===e.QUMARK_CODE){if(this.expr.charCodeAt(this.index+1)!==e.PERIOD_CODE)break;i=!0,this.index+=2,this.gobbleSpaces(),r=this.code}this.index++,r===e.OBRACK_CODE?((t={type:e.MEMBER_EXP,computed:!0,object:t,property:this.gobbleExpression()}).property||this.throwError('Unexpected "'+this.char+'"'),this.gobbleSpaces(),r=this.code,r!==e.CBRACK_CODE&&this.throwError("Unclosed ["),this.index++):r===e.OPAREN_CODE?t={type:e.CALL_EXP,arguments:this.gobbleArguments(e.CPAREN_CODE),callee:t}:(r===e.PERIOD_CODE||i)&&(i&&this.index--,this.gobbleSpaces(),t={type:e.MEMBER_EXP,computed:!1,object:t,property:this.gobbleIdentifier()}),i&&(t.optional=!0),this.gobbleSpaces(),r=this.code}return t}gobbleNumericLiteral(){let t,r,i="";for(;e.isDecimalDigit(this.code);)i+=this.expr.charAt(this.index++);if(this.code===e.PERIOD_CODE)for(i+=this.expr.charAt(this.index++);e.isDecimalDigit(this.code);)i+=this.expr.charAt(this.index++);if(t=this.char,"e"===t||"E"===t){for(i+=this.expr.charAt(this.index++),t=this.char,"+"!==t&&"-"!==t||(i+=this.expr.charAt(this.index++));e.isDecimalDigit(this.code);)i+=this.expr.charAt(this.index++);e.isDecimalDigit(this.expr.charCodeAt(this.index-1))||this.throwError("Expected exponent ("+i+this.char+")")}return r=this.code,e.isIdentifierStart(r)?this.throwError("Variable names cannot start with a number ("+i+this.char+")"):(r===e.PERIOD_CODE||1===i.length&&i.charCodeAt(0)===e.PERIOD_CODE)&&this.throwError("Unexpected period"),{type:e.LITERAL,value:parseFloat(i),raw:i}}gobbleStringLiteral(){let t="";const r=this.index,i=this.expr.charAt(this.index++);let s=!1;for(;this.index<this.expr.length;){let e=this.expr.charAt(this.index++);if(e===i){s=!0;break}if("\\"===e)switch(e=this.expr.charAt(this.index++),e){case"n":t+="\n";break;case"r":t+="\r";break;case"t":t+="\t";break;case"b":t+="\b";break;case"f":t+="\f";break;case"v":t+="\v";break;default:t+=e}else t+=e}return s||this.throwError('Unclosed quote after "'+t+'"'),{type:e.LITERAL,value:t,raw:this.expr.substring(r,this.index)}}gobbleIdentifier(){let t=this.code,r=this.index;for(e.isIdentifierStart(t)?this.index++:this.throwError("Unexpected "+this.char);this.index<this.expr.length&&(t=this.code,e.isIdentifierPart(t));)this.index++;return{type:e.IDENTIFIER,name:this.expr.slice(r,this.index)}}gobbleArguments(t){const r=[];let i=!1,s=0;for(;this.index<this.expr.length;){this.gobbleSpaces();let n=this.code;if(n===t){i=!0,this.index++,t===e.CPAREN_CODE&&s&&s>=r.length&&this.throwError("Unexpected token "+String.fromCharCode(t));break}if(n===e.COMMA_CODE){if(this.index++,s++,s!==r.length)if(t===e.CPAREN_CODE)this.throwError("Unexpected token ,");else if(t===e.CBRACK_CODE)for(let e=r.length;e<s;e++)r.push(null)}else if(r.length!==s&&0!==s)this.throwError("Expected comma");else{const t=this.gobbleExpression();t&&t.type!==e.COMPOUND||this.throwError("Expected comma"),r.push(t)}}return i||this.throwError("Expected "+String.fromCharCode(t)),r}gobbleGroup(){this.index++;let t=this.gobbleExpressions(e.CPAREN_CODE);if(this.code===e.CPAREN_CODE)return this.index++,1===t.length?t[0]:!!t.length&&{type:e.SEQUENCE_EXP,expressions:t};this.throwError("Unclosed (")}gobbleArray(){return this.index++,{type:e.ARRAY_EXP,elements:this.gobbleArguments(e.CBRACK_CODE)}}}const t=new class{add(e,t,r){if("string"!=typeof arguments[0])for(let e in arguments[0])this.add(e,arguments[0][e],arguments[1]);else(Array.isArray(e)?e:[e]).forEach(function(e){this[e]=this[e]||[],t&&this[e][r?"unshift":"push"](t)},this)}run(e,t){this[e]=this[e]||[],this[e].forEach(function(e){e.call(t&&t.context?t.context:t,t)})}};Object.assign(e,{hooks:t,plugins:new class{constructor(e){this.jsep=e,this.registered={}}register(...e){e.forEach(e=>{if("object"!=typeof e||!e.name||!e.init)throw new Error("Invalid JSEP plugin format");this.registered[e.name]||(e.init(this.jsep),this.registered[e.name]=e)})}}(e),COMPOUND:"Compound",SEQUENCE_EXP:"SequenceExpression",IDENTIFIER:"Identifier",MEMBER_EXP:"MemberExpression",LITERAL:"Literal",THIS_EXP:"ThisExpression",CALL_EXP:"CallExpression",UNARY_EXP:"UnaryExpression",BINARY_EXP:"BinaryExpression",ARRAY_EXP:"ArrayExpression",TAB_CODE:9,LF_CODE:10,CR_CODE:13,SPACE_CODE:32,PERIOD_CODE:46,COMMA_CODE:44,SQUOTE_CODE:39,DQUOTE_CODE:34,OPAREN_CODE:40,CPAREN_CODE:41,OBRACK_CODE:91,CBRACK_CODE:93,QUMARK_CODE:63,SEMCOL_CODE:59,COLON_CODE:58,unary_ops:{"-":1,"!":1,"~":1,"+":1},binary_ops:{"||":1,"??":1,"&&":2,"|":3,"^":4,"&":5,"==":6,"!=":6,"===":6,"!==":6,"<":7,">":7,"<=":7,">=":7,"<<":8,">>":8,">>>":8,"+":9,"-":9,"*":10,"/":10,"%":10,"**":11},right_associative:new Set(["**"]),additional_identifier_chars:new Set(["$","_"]),literals:{true:!0,false:!1,null:null},this_str:"this"}),e.max_unop_len=e.getMaxKeyLen(e.unary_ops),e.max_binop_len=e.getMaxKeyLen(e.binary_ops);const r=t=>new e(t).parse(),i=Object.getOwnPropertyNames(class{});Object.getOwnPropertyNames(e).filter(e=>!i.includes(e)&&void 0===r[e]).forEach(t=>{r[t]=e[t]}),r.Jsep=e;var s={name:"ternary",init(e){e.hooks.add("after-expression",function(t){if(t.node&&this.code===e.QUMARK_CODE){this.index++;const r=t.node,i=this.gobbleExpression();if(i||this.throwError("Expected expression"),this.gobbleSpaces(),this.code===e.COLON_CODE){this.index++;const s=this.gobbleExpression();if(s||this.throwError("Expected expression"),t.node={type:"ConditionalExpression",test:r,consequent:i,alternate:s},r.operator&&e.binary_ops[r.operator]<=.9){let i=r;for(;i.right.operator&&e.binary_ops[i.right.operator]<=.9;)i=i.right;t.node.test=i.right,i.right=t.node,t.node=r}}else this.throwError("Expected :")}})}};return r.plugins.register(s),r}();
//# sourceMappingURL=jsep.iife.min.js.map
function createExprEvaluator(parser) {
  var hasOwn = Object.prototype.hasOwnProperty;
  var toStr = Object.prototype.toString;

  function fail(message) {
    var err = new Error(message);
    err.code = 'E_EXPR';
    throw err;
  }

  function isNum(v) {
    return typeof v === 'number' && Number.isFinite(v);
  }

  function isDate(v) {
    return toStr.call(v) === '[object Date]';
  }

  function isValidDate(v) {
    return isDate(v) && !isNaN(v.getTime());
  }

  function isPlainObject(v) {
    if (v === null || typeof v !== 'object') return false;
    if (toStr.call(v) !== '[object Object]') return false;
    var proto = Object.getPrototypeOf(v);
    return proto === Object.prototype || proto === null;
  }

  var identRe = /^[A-Za-z_][A-Za-z0-9_]*$/;

  var mathFns = {
    abs: function (x) { if (!isNum(x)) fail('abs 的参数必须是数字'); return checkFinite(Math.abs(x)); },
    min: function (a, b) { checkArgs(arguments, 2); if (!isNum(a) || !isNum(b)) fail('min 的参数必须是数字'); return checkFinite(Math.min(a, b)); },
    max: function (a, b) { checkArgs(arguments, 2); if (!isNum(a) || !isNum(b)) fail('max 的参数必须是数字'); return checkFinite(Math.max(a, b)); },
    floor: function (x) { if (!isNum(x)) fail('floor 的参数必须是数字'); return checkFinite(Math.floor(x)); },
    ceil: function (x) { if (!isNum(x)) fail('ceil 的参数必须是数字'); return checkFinite(Math.ceil(x)); },
    round: function (x) {
      if (!isNum(x)) fail('round 的参数必须是数字');
      var r = x < 0 ? -Math.floor(-x + 0.5) : Math.floor(x + 0.5);
      return checkFinite(r);
    },
    pow: function (x, y) {
      checkArgs(arguments, 2);
      if (!isNum(x) || !isNum(y)) fail('pow 的参数必须是数字');
      return checkFinite(Math.pow(x, y));
    },
    sqrt: function (x) {
      if (!isNum(x)) fail('sqrt 的参数必须是数字');
      if (x < 0) fail('sqrt 不能对负数开方');
      return checkFinite(Math.sqrt(x));
    }
  };

  var strFns = {
    len: function (s) { if (typeof s !== 'string') fail('len 的参数必须是字符串'); return Array.from(s).length; },
    contains: function (s, part) { checkArgs(arguments, 2); if (typeof s !== 'string' || typeof part !== 'string') fail('contains 的参数必须是字符串'); return s.indexOf(part) !== -1; },
    startsWith: function (s, prefix) { checkArgs(arguments, 2); if (typeof s !== 'string' || typeof prefix !== 'string') fail('startsWith 的参数必须是字符串'); return s.slice(0, prefix.length) === prefix; },
    endsWith: function (s, suffix) { checkArgs(arguments, 2); if (typeof s !== 'string' || typeof suffix !== 'string') fail('endsWith 的参数必须是字符串'); return suffix.length <= s.length && s.slice(s.length - suffix.length) === suffix; },
    lower: function (s) { if (typeof s !== 'string') fail('lower 的参数必须是字符串'); return s.toLowerCase(); },
    upper: function (s) { if (typeof s !== 'string') fail('upper 的参数必须是字符串'); return s.toUpperCase(); },
    trim: function (s) { if (typeof s !== 'string') fail('trim 的参数必须是字符串'); return s.trim(); }
  };

  function dateAdd(value, amount, unit) {
    checkArgs(arguments, 3);
    if (!isDate(value)) fail('dateAdd 的第一个参数必须是日期');
    if (isNaN(value.getTime())) fail('日期无效');
    if (typeof amount !== 'number' || !Number.isFinite(amount) || !Number.isInteger(amount)) fail('dateAdd 的数量必须是整数');
    if (typeof unit !== 'string' || (unit !== 'hour' && unit !== 'day')) fail('dateAdd 的单位只支持 "hour" 或 "day"');
    var step = unit === 'day' ? 86400000 : 3600000;
    var time = value.getTime() + amount * step;
    if (!Number.isFinite(time) || Math.abs(time) > 8640000000000000) fail('日期计算结果超出有效范围');
    return new Date(time);
  }

  var functions = {};
  var arities = { abs: 1, min: 2, max: 2, floor: 1, ceil: 1, round: 1, pow: 2, sqrt: 1, len: 1, contains: 2, startsWith: 2, endsWith: 2, lower: 1, upper: 1, trim: 1, dateAdd: 3 };
  var fnNames = Object.keys(mathFns).concat(Object.keys(strFns)).concat(['dateAdd']);
  for (var k = 0; k < fnNames.length; k++) functions[fnNames[k]] = mathFns[fnNames[k]] || strFns[fnNames[k]] || dateAdd;

  function checkArgs(args, expected) {
    if (args.length !== expected) fail('函数参数个数不正确');
  }

  function checkFinite(v) {
    if (typeof v !== 'number' || !Number.isFinite(v)) fail('计算结果不是有限数字');
    return v;
  }

  function validateParamValue(v) {
    if (typeof v === 'number') {
      if (!Number.isFinite(v)) fail('参数值类型不支持：数字必须是有限数');
      return;
    }
    if (typeof v === 'string' || typeof v === 'boolean' || v === null) return;
    if (isDate(v)) {
      if (isNaN(v.getTime())) fail('参数值类型不支持：日期无效');
      return;
    }
    fail('参数值类型不支持');
  }

  function prepareParams(params) {
    if (params === undefined) return Object.create(null);
    if (!isPlainObject(params)) fail('参数对象必须是普通对象');
    var out = Object.create(null);
    var keys = Object.keys(params);
    for (var i = 0; i < keys.length; i++) {
      var key = keys[i];
      if (!identRe.test(key)) fail('参数名不合法：' + key);
      var v = params[key];
      validateParamValue(v);
      out[key] = v;
    }
    return out;
  }

  function evalNode(root, scope) {
    var frames = [{ node: root, state: 0 }];
    var vals = [];
    while (frames.length > 0) {
      var f = frames[frames.length - 1];
      var node = f.node;
      if (!node || typeof node !== 'object') fail('表达式语法错误');
      switch (node.type) {
        case 'Literal':
          if (typeof node.value === 'number' && !Number.isFinite(node.value)) fail('数字字面量无效');
          vals.push(node.value);
          frames.pop();
          break;
        case 'Identifier':
          if (!hasOwn.call(scope, node.name)) fail('变量未传：' + node.name);
          vals.push(scope[node.name]);
          frames.pop();
          break;
        case 'UnaryExpression':
          if (f.state === 0) {
            f.state = 1;
            frames.push({ node: node.argument, state: 0 });
          } else {
            var uv = vals.pop();
            frames.pop();
            if (node.operator === '-') {
              if (!isNum(uv)) fail('负号只支持数字');
              vals.push(checkFinite(-uv));
            } else if (node.operator === '!') {
              if (typeof uv !== 'boolean') fail('逻辑运算只接受布尔值');
              vals.push(!uv);
            } else {
              fail('不支持的运算符：' + node.operator);
            }
          }
          break;
        case 'BinaryExpression':
          if (f.state === 0) {
            f.state = 1;
            frames.push({ node: node.left, state: 0 });
          } else if (f.state === 1) {
            var lv = vals.pop();
            if (node.operator === '&&' || node.operator === '||') {
              if (typeof lv !== 'boolean') fail('逻辑运算只接受布尔值');
              if (node.operator === '&&' && lv === false) {
                frames.pop();
                vals.push(false);
                break;
              }
              if (node.operator === '||' && lv === true) {
                frames.pop();
                vals.push(true);
                break;
              }
            }
            f.left = lv;
            f.state = 2;
            frames.push({ node: node.right, state: 0 });
          } else {
            var rv = vals.pop();
            frames.pop();
            if (node.operator === '&&' || node.operator === '||') {
              if (typeof rv !== 'boolean') fail('逻辑运算只接受布尔值');
              vals.push(rv);
            } else {
              vals.push(applyBinary(node.operator, f.left, rv));
            }
          }
          break;
        case 'ConditionalExpression':
          if (f.state === 0) {
            f.state = 1;
            frames.push({ node: node.test, state: 0 });
          } else {
            var tv = vals.pop();
            if (typeof tv !== 'boolean') fail('三元条件必须是布尔值');
            frames.pop();
            frames.push({ node: tv ? node.consequent : node.alternate, state: 0 });
          }
          break;
        case 'CallExpression': {
          if (!node.callee || node.callee.type !== 'Identifier') fail('不支持调用该内容');
          var fn = functions[node.callee.name];
          if (!fn) fail('未知函数：' + node.callee.name);
          if (f.state === 0) {
            f.args = [];
            f.state = 2;
            if (node.arguments.length > 0) {
              frames.push({ node: node.arguments[0], state: 0 });
              break;
            }
          } else {
            f.args.push(vals.pop());
            if (f.args.length < node.arguments.length) {
              frames.push({ node: node.arguments[f.args.length], state: 0 });
              break;
            }
          }
          frames.pop();
          vals.push(callFunction(node.callee.name, fn, f.args));
          break;
        }
        default:
          fail('表达式包含不支持的写法');
      }
    }
    if (vals.length !== 1) fail('表达式求值失败');
    return vals[0];
  }

  function callFunction(name, fn, args) {
    checkArgs(args, arities[name]);
    return fn.apply(null, args);
  }

  function applyBinary(op, a, b) {
    switch (op) {
      case '+':
        if (typeof a === 'number' && typeof b === 'number') return checkFinite(a + b);
        if (typeof a === 'string' && typeof b === 'string') return a + b;
        fail('类型不匹配：加号只支持两个数字或两个字符串');
        break;
      case '-':
        checkNums(a, b, '-'); return checkFinite(a - b);
      case '*':
        checkNums(a, b, '*'); return checkFinite(a * b);
      case '/':
        checkNums(a, b, '/'); if (b === 0) fail('不能除以零'); return checkFinite(a / b);
      case '%':
        checkNums(a, b, '%'); if (b === 0) fail('不能对零取余'); return checkFinite(a % b);
      case '==':
        return looseEqual(a, b);
      case '!=':
        return !looseEqual(a, b);
      case '<':
      case '<=':
      case '>':
      case '>=':
        return compare(a, b, op);
      default:
        fail('不支持的运算符：' + op);
    }
  }

  function checkNums(a, b, op) {
    if (!isNum(a) || !isNum(b)) fail('类型不匹配：' + op + ' 只支持数字');
  }

  function looseEqual(a, b) {
    if (a === null || b === null) return a === null && b === null;
    if (typeof a !== typeof b) {
      if (isDate(a) || isDate(b)) return false;
      return false;
    }
    if (isDate(a)) {
      if (!isValidDate(a) || !isValidDate(b)) fail('日期无效');
      return a.getTime() === b.getTime();
    }
    return a === b;
  }

  function compare(a, b, op) {
    if (a === null || b === null) fail('空值不能参与大小比较');
    var ta = isDate(a) ? 'date' : typeof a;
    var tb = isDate(b) ? 'date' : typeof b;
    if (ta !== tb) fail('类型不匹配：不能比较不同类型');
    if (ta !== 'number' && ta !== 'string' && ta !== 'date') fail('类型不匹配：该类型不支持大小比较');
    var x = a, y = b;
    if (ta === 'date') {
      if (!isValidDate(a) || !isValidDate(b)) fail('日期无效');
      x = a.getTime(); y = b.getTime();
    }
    if (op === '<') return x < y;
    if (op === '<=') return x <= y;
    if (op === '>') return x > y;
    return x >= y;
  }

  return {
    eval: function (expression, params) {
      if (typeof expression !== 'string') fail('表达式必须是字符串');
      if (expression.trim().length === 0) fail('表达式不能为空');
      if (expression.length > 2000) fail('表达式过长');
      var scope = prepareParams(params);
      var ast;
      try {
        ast = parser(expression);
      } catch (e) {
        fail('表达式语法错误');
      }
      try {
        return evalNode(ast, scope);
      } catch (e) {
        if (e && e.code === 'E_EXPR') throw e;
        fail('表达式求值失败');
      }
    }
  };
}
