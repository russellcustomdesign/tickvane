// Keeps one broken panel from blanking the whole window: shows the error and a way back.
import { Component, type ErrorInfo, type ReactNode } from "react";

interface Props { title: string; back: string; onBack?: () => void; children: ReactNode }
interface State { error: Error | null }

export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };
  static getDerivedStateFromError(error: Error): State { return { error }; }
  componentDidCatch(error: Error, info: ErrorInfo) { console.error("UI error:", error, info.componentStack); }
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="crash" role="alert">
        <h2>{this.props.title}</h2>
        <pre>{String(this.state.error.message || this.state.error)}</pre>
        {this.props.onBack && <button type="button" className="primary" onClick={() => { this.setState({ error: null }); this.props.onBack?.(); }}>{this.props.back}</button>}
      </div>
    );
  }
}
